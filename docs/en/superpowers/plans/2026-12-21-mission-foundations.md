> 2026-12-23 · Baseline a884db8 · [System design](../../mission-analysis-design.md) · [Sequence](../../project-plan.md) · [中文](../../../superpowers/plans/2026-12-21-mission-foundations.md) · Draft for review

# Mission analysis foundations implementation plan

**Goal**　Prevent undefined pointing, mismatched dynamical owners and broken references from producing apparently valid access intervals or orbital rows.

**Architecture**　Rust scenario code checks object roles and resolved state identity. Access and reporting consume checked references and states in one immutable scenario. The engine owns commands, history and file transactions. Reproduce failures first, then check for numerical changes on valid input.

## Global constraints

- Baseline c30f1cb read schemas 11–13 and wrote 13. The identity stage introduces schema 14 under the [version policy](../../versioning-and-changelog.md). Preserve original bytes and test rejection of other versions.
- Limit scenarios to 10,000 objects and 8 MiB per native file. Each sensor can reference one immediate parent and one tracking target. Neither can itself be a sensor. Depth is bounded.
- Keep dynamical owner, display center and coordinate origin distinct. Use minutes from the scenario epoch on TAI, km and km/s in the requested frame. Earth access uses ECEF. Orbit reports use ICRF. Return an error on unavailable states without filling zeros or changing models.
- Whitelist only useful kinds, counts, units, time scales, frames, NAIF IDs and outcomes for DEBUG. Omit names, paths, documents and secrets. No new dependencies or changes to CI.
- Record counterexamples before production edits. Report observed results. Repeated calculations using the same code establish consistency only. External accuracy, throughput and STK agreement remain unverified pending independent measurement.
- The pending 0.1.116 branch uses one product version per PR. Maintain one changelog entry. No pushes to main, releases or history rewriting.

## Acceptance unit · P1a references and host checks

### 1　Share link rules across create, edit and reopen

- [x] Build facility P, target T and sensor S in `crates/engine/src/unit_tests/m4_tests.rs` and `crates/scenario/src/lib.rs`. After tracking T from P, reject the following edit. Compare serialized bytes and undo depth. Creation and file load must also reject tracking the parent.
```json
{"method":"sensor.set","params":{"name":"S","boresight":"tracking","target":"P"}}
```
- [x] Run `cargo test -p stkcraft-engine -p stkcraft-scenario --lib mission_foundation --no-fail-fast` and record prior behavior. A parent and target with identical identity have a zero direction vector at every time.
- [x] Implement borrowed links in `crates/scenario/src/lib.rs` for add_sensor_with_fov, set_sensor, from_parts and access. Allow satellites or facilities as parents, plus ground targets as tracking targets. Validate before writing and index the complete file before resolving forward references.
```rust
if boresight.target() == Some(parent) {
    return Err(ScenarioError::InvalidValue("sensor cannot track its own parent".into()));
}
```
- [x] Rerun cases covering rename, removal, undo, reopen, reordered objects and duplicate or dangling references. Verify failed loads preserve the current scenario and synthetic source bytes.

### 2　Check dynamical owners and sensor directions

- [x] In `crates/access/src/lib.rs` and `crates/report/src/lib.rs`, change only parent_body in a valid state at the start, stop and an interior instant. Keep values finite and preserve time and frame. Assert dependency failure at the injected time and no partial results.
```rust
let mut state = scenario.object_state(name, frame, minutes)?;
state.parent_body = BodyId::Mars;
Ok(state)
```
- [x] Run `cargo test -p stkcraft-access -p stkcraft-report --lib mission_foundation --no-fail-fast` and record failures. Include illegal sensor nesting and distinct objects in the same position. Isolate the cycle in a child process to protect the test runner.
- [x] Add an owner check to the scenario resolver. Separate sensor resolution from terminal resolution in access and reject undefined tracking directions. Check each report bound and every row against the declared owner, preserving valid non-Earth ICRF states.
```rust
if state.parent_body != expected {
    return Err(ScenarioError::InvalidValue("state resolver returned the wrong host".into()));
}
```
- [x] Check both directions of an equatorial pass. At 500 km height, 7 km/s transverse speed and a 45° elevation threshold, the boundaries are 500/7 seconds on either side of closest approach. Require errors within the requested tolerance. Compare unchanged inputs against the baseline window by window. Check success and failure traces and absence of names and paths.

### 3　Review and delivery

- [x] Review requirements, counterexamples and changes. Update `CHANGELOG.md`, `docs/en/CHANGELOG.md` and the English plan. Run `cargo xtask changelog --check`, `cargo xtask version remote-check` and `cargo xtask ci`. Investigate failures and rerun. Review scope, version and Git status before committing.

## Evidence and interpretation

1. At baseline all three create, edit and load counterexamples failed. The isolated test process overflowed its stack on a cycle introduced through mutable Rust fields. The native file loader already refused sensor parents of the wrong kind. The invalid interior direction previously produced a full window from −1 to +1 minutes.
2. Reproduce the geometry check with `cargo test -p stkcraft-access --lib mission_foundation_tracking_after -- --nocapture`. The equatorial station tracks a stationary point 1 km above it. A 45° cone and a 45° elevation threshold give the same boundary for this pass. After renaming and reloading, a 10 s grid with 0.01 s tolerance returned about ±71.430664 s in both directions. The maximum absolute difference against ±500/7 s was about 0.002093 s. This is synthetic ECEF geometry, independent of orbit propagation.
3. Repeat the [demo experiment](../../mission-analysis-design.md) with the same zero EOP and seven step/tolerance pairs in seconds (30/0.5, then 300, 120, 60, 30, 10 and 5 at 0.05). Compare each run only with its matching a884db8 run. All 194 start/stop pairs matched at the CLI output precision. The demo CSV text was unchanged. The 300 s grid still missed two windows relative to 5 s. Neither grid establishes ground truth.
4. During review a synthetic direction (100, 60, 0) km and a 10⁻⁷° half-angle exposed an on-axis misclassification in an intermediate implementation. Inverse cosine alone loses small angular separations. Use atan2 of cross-product magnitude and dot product for unit vectors. Independent transverse offsets checked 5×10⁻⁸° inside and 2×10⁻⁷° outside. Opposite directions gave 180°. This numerical boundary case cannot establish instrument resolution.

5. A zero half-angle constraint used an axial offset of (1, 13, 0) km. An intermediate double normalization lost the entire window. Normalizing both directions once during the aperture check accepts the exact axis and excludes a 10⁻¹⁰ km transverse offset without widening the requested angle.

## P1a persistent identity implementation and verification order

1. Save the bundled historical scenario with the previous CLI. Preserve the schema 13 file and its SHA-256. Demonstrate the gap with command and file contract tests.
2. Schema 14 stores a positive `objectId` and a scenario-wide `lastObjectId` high-water mark shared by satellites, facilities, targets and sensors. Resolve only `parentId` and `boresight.targetId` on disk and check their types. Never recycle numbers after deletion, undo or reopening. Reject creation on exhaustion.
3. Exercise rename, retarget, deletion, branching history, object reordering, CLI and control. Reject duplicate, dangling, cyclic, wrong-version and damaged inputs. Check the live session and original bytes. Keep the original and open a copy with a matching build. No automatic upgrade is included.
4. Compare historical access intervals and reports again. Separate structural negative cases from internal regressions. Record results after the workspace checks. STK accuracy requires an external measurement.

### Observed results for persistent identity

- Before the change, the stored label could redirect a sensor, rejected edits changed the scene identity, and a UTC display failure could replace the active project. Exercise the checks with `cargo test --workspace persistent_object_identity`. Corruptions and out-of-range epochs test error handling only.
- The old CLI saved `scenario.demo` as 1,641 bytes in schema 13. Loading it with the new CLI failed with an unsupported version. SHA-256 before and after was `a576a4cce4bfee9c6619e53462e769e8cb58a18965075576932a5a7d96536fb6`.
- In the historical demo, compute Goldstone Sensor to ISS (ZARYA) over the default interval, step 30 s, tolerance 0.5 s, EOP `zero_default`. Rename the facility and satellite, save, restart the CLI and repeat. Sensor, parent and target kept IDs 6, 3 and 1. All 50 windows matched. The separate 10° facility runs reproduced the 194 intervals and CSV from the earlier regression. This measures repeatability only.

## P1b entry check for external data

1. Reproduce five early exits in the ephemeris crate from a working directory without a relative kernel folder. Run the optional suite from the repository root. Preserve any failures.
2. Verify SHA-256 against the pinned catalog or the dated local inventory, independently of bytes under test. Use the actual leap-seconds kernel for Titan. Declare the dynamical convention for the Mars GM binding. Do not change physical tolerances.
3. Require contributions from both SPKs for Jupiter 599. Reject a missing target without substituting its barycenter. Compare the composed state to the sum of the two segments at the same TDB epoch. This checks routing and composition only.
4. Missing files or digest mismatches must fail an explicit external run. Default offline checks must report these tests as ignored. Rerun both suites and record source requirements and evidence.

### P1b external reference check for SPK frame 1

Use [JPL DE440 check values](https://ssd.jpl.nasa.gov/ftp/eph/planets/ascii/de440/testpo.440) independently of STKCraft. Before touching the numerical path, select every row for Earth relative to the solar system barycenter (DE codes 3 and 12, NAIF 399 and 0) inside DE440s coverage. Compare positions in km and velocities in km per TDB second. Use TDB seconds since JD 2451545.0, 86400 seconds per day and 149597870.7 km per au. Freeze implementation regression limits at 0.00001 km and 0.0000000001 km/s per component. These limits do not describe orbit uncertainty.

Check source identities before applying the [NAIF frame convention](https://naif.jpl.nasa.gov/pub/naif/toolkit_docs/C/req/frames.html#ICRF%20vs%20J2000). Avoid changing explicit mean J2000 or EME2000 conversions. Compare exactly the same rows after the correction and report counts and maximum component differences separately.

### P1b results and reproduction

Five ephemeris tests returned early in a crate working directory. From the workspace root the original optional run had 19 passes and three failures. Two Titan cases lacked the time kernel and the Mars GM binding lacked a dynamical convention. The updated tests load the pinned LSK and specify `barycentricTdbScaled` for that binding. A separate offline test exercises the analytic UI fallback. An explicit external test now fails on missing or mismatched data.

Prepare these unmodified files outside version control in `kernels/naif/`. Check the first four SHA-256 values in the [managed catalog](../../../../assets/naif/kernels.tsv). The [test source list](../../../../tests/support/naif.rs) pins the final three from the local 2026-11-09 inventory.

| File | Bytes |
|---|---:|
| naif0012.tls | 5257 |
| de440s.bsp | 32726016 |
| jup365.bsp | 1136581632 |
| sat441.bsp | 661592064 |
| moon_pa_de440_200625.bpc | 12863488 |
| gm_de440.tpc | 12406 |
| pck00011.tpc | 131226 |

Set `STKCRAFT_DE440_TESTPO` to the absolute path of JPL's original `testpo.440` or place it alongside the kernels. The file has 858238 bytes with SHA-256 `45084a7f406b8e41032e7d99dd8042d4df97a9f752a68c06d1a27af16693429f`. Run `cargo test -p stkcraft-ephem --lib de440s_matches_published -- --ignored --nocapture` for the scalar comparison. Run `cargo test --workspace --no-fail-fast -- --ignored --test-threads=2` for all optional checks, including GPU tests.

The old reader added a mean J2000 frame bias to data already aligned with ICRF. The Rust test and separate CLI run via `kernel.state` at identical TDB epochs gave these maximum absolute component differences from the published values.

| Component | Count | Before | After |
|---|---:|---:|---:|
| Position (km) | 11 | 10.827369257807732 | 5.960464477539063e-8 |
| Velocity (km per TDB second) | 15 | 2.3901152710337215e-6 | 7.105427357601002e-15 |

These are individual components of the same DE440 solution. This checks the reader and frame interpretation for the sampled Earth states. It does not measure orbit prediction accuracy or STK agreement. No corresponding component comparison has been made for the other catalog SPKs.

All 25 optional tests passed, including five GPU checks. The reference test also rejected a missing path and a different file. Separately, deliberately overflowing coefficients and a two-edge sum exposed non-finite states. Both regression cases failed before the guard and passed after it. They check error handling only.

## P1b state identity and cross-entry verification

1. On 4a4382f, swap two historical satellites with the same host, shift TAI and change the origin. Access, orbit tables and graphics must reject mismatches even with finite vectors. Repeat with equal IDs in distinct scenes and with in-place changes to the propagator or EOP.
2. Bind the scenario instance, object and position source IDs, exact TAI epoch, origin, model parameters and data inputs when producing a state. Consumers independently derive expectations from the current request and check identity, frame and owner. Sensors retain their own ID and identify the actual mount providing position. Preserve existing refusals.
3. Align JSON provenance for object, satellite, access and report responses. Distinguish computed results from supplied windows. Check fixed-frame origins on and off Earth, canonical TLE digests, OEM and GM file bindings, EOP and units. Keep raw inputs and paths out of diagnostics.
4. Repeat the historical window regression and check published SGP4 TEME positions. Report injected failures, internal consistency and external comparisons separately.

### P1b state verification

**External reference.** Use [Vallado et al., AIAA 2006-6753 Rev. 3, appendices D and E, case 00005](https://celestrak.org/publications/AIAA/2006-6753/AIAA-2006-6753-Rev3.pdf#page=36). The epoch is 2000-06-27T18:50:19.733568Z. The SHA-256 of the two TLE lines each terminated with LF is `fc7914d7338116083b25bef90b3c0a6b20345bbb2c76993b84891857fc653419`. Query CLI `object.state` at 0 and 360 minutes in TEME, km and km/s on 4a4382f and 8abbf63 before the subsequent drag correction. Each row reports the largest absolute component difference across both epochs and all three axes.

| Quantity | Components | Preset regression limit | 4a4382f | 8abbf63 |
|---|---:|---:|---:|---:|
| Position km | 6 | 1e-4 | 1.0225863e-5 | 1.0225863e-5 |
| Velocity km/s | 6 | 1e-7 | 1.0132933e-3 | 8.4608187e-9 |

The prior one-second position difference discarded SGP4 velocity. Preserve it and account for axis rotation during transforms. J2 and J4 retain the trajectory derivative because the instantaneous two-body velocity omits the moving plane and periapsis. At 360 minutes on the same input, both models agree within 1e-6 km/s in vector norm with a separate fourth-order derivative from positions at offsets ±0.125 and ±0.25 s. This checks derivative consistency only. The reference case cannot establish forecast uncertainty, accuracy for other models or STK parity.

**Internal regression and fault injection at 8abbf63.** All 194 intervals across seven historical settings and the computed access CSV matched the earlier results. Reject swaps under the same host, 1 ns shifts, heliocentric substitutions, different scenes and modified inputs. The lunar OEM cache test uses a constructed relative trajectory to exercise the code. With the digest-checked NAIF leap-second kernel and DE440s, confirm a changed host contribution before rejecting the stale sample. Withdrawing OEM availability also invalidates earlier samples. These checks contribute no external reference components.

**Reproduction.** Run `cargo test --workspace identity`. With the external data described above run `cargo test -p stkcraft-engine --lib mission_identity_lunar_oem -- --ignored`. Check the sources, TAI epochs, owner, frame and origin in `stateContext` against the [protocol](../../control-protocol.md). The display centre never changes ownership. Supplied windows have unverified provenance.

### P1b extended SGP4 checks

1. Keep the same component limits of 1e-4 km and 1e-7 km/s. Use every published elapsed time for near-Earth cases 00005 (0–4320 min, 360 min spacing) and 06251 (0–2880 min, 120 min spacing). Use the TLE epoch and elapsed minutes directly. Calendar labels in the output table have rounding differences.
2. Preserve the CLI results for 8abbf63. Check the atmospheric drag term against the [Spacetrack Report No. 3 equations, C2 on printed page 11](https://celestrak.org/NORAD/documentation/spacetrk.pdf#page=14). Confirm both final epochs fail before making a change. Keep the deep-space implementation unchanged.
3. Repeat every time and component. Recompute the historical access windows. Report counts, one-to-one boundary offsets, unmatched windows, splits and merges. No external access reference is assumed.

### P1b multi-day results

The near-Earth initialization used only the spherical contribution to C2. The omitted J2 term affects the drag coefficient C1 and accumulates in the orbital phase. Both new endpoint tests failed on 8abbf63. Restoring the term leaves the deep-space branch unchanged. Run `cargo test -p stkcraft-astro --lib sgp4_vallado_` to repeat the endpoint checks.

Use Appendix D of [Vallado et al., Rev. 3](https://celestrak.org/publications/AIAA/2006-6753/AIAA-2006-6753-Rev3.pdf#page=34) for the TLEs. Case 06251 has epoch 2006-06-25T19:46:43.980096Z and the LF-terminated digest `63aba50db815f50b03045fdc980b5209c6f268edc3db0237ea2914b7e5f1d437`. In the CLI set each scenario epoch to the TLE epoch, use SGP4 and request `object.state` in TEME for each elapsed minute value in Appendix E. The table gives maximum absolute component differences. Each count covers all three axes.

| Case | Unit | Components | 8abbf63 | Over limit | Corrected | Over limit |
|---|---|---:|---:|---:|---:|---:|
| 00005 | km | 39 | 1.5978952e-3 | 22 | 9.4896677e-9 | 0 |
| 00005 | km/s | 39 | 1.2228353e-6 | 22 | 4.9664362e-10 | 0 |
| 06251 | km | 75 | 1.2392550e-1 | 70 | 1.1140457e-8 | 0 |
| 06251 | km/s | 75 | 1.3450280e-4 | 71 | 4.9087223e-10 | 0 |

All 228 components met the original limits. Agreement at the rounding level of published numbers constrains implementation differences only. These are two near-Earth cases. Physical prediction accuracy, deep-space accuracy and STK parity remain unverified.

**Access impact.** Repeating the seven settings with the corrected model gave 194 one-to-one matches by positive overlap with 8abbf63, zero unmatched intervals in either direction, zero splits and zero merges. Maximum absolute start or stop changes in seconds were 0.46875 for 30/0.5, 0.25635 for 300/0.05, 0.26367 for 120/0.05, 60/0.05 and 30/0.05, and 0.27344 for 10/0.05 and 5/0.05. Each pair is step/tolerance in seconds. These differences reflect a changed trajectory. The coarse grid still misses two windows relative to 5 s. See [current totals](../../mission-analysis-design.md).

**Lifecycle checks.** Invalidate restored samples on undo and redo, and invalidate previously available element states when the session withdraws its GM verification. Query the actual sensor through the resolver while using its mount for site masks. An unsupported OEM-mounted sensor must give a dependency error in either direction, including recomputed reports.

## P1b access event implementation order

1. Freeze the aa16013 comparison. Replay the embedded Goldstone to ISS scenario over 0–10080 TAI minutes with a 10° minimum elevation. At 0.05 s tolerance the 300 s and 5 s grids returned 26 and 28 windows. The latter is an internal comparator only. Use [STK access options](https://help.agi.com/stk/content/stk/tools-01a.htm) for public interaction semantics only.
2. Write failing cases first. Derive short passes, grazing and excluded intervals independently from the range and elevation equations. Exercise clipping, a direction change across midnight, an interior dependency failure and exhausted budgets. Analytic functions and injected failures test the algorithm only. They provide no evidence of orbital or STK accuracy.
3. Retain fixed sampling for comparisons. Bound adaptive discovery and refinement together. Never erase an observed gap to meet a tolerance. Attach the rejected constraints on the final bracket or the analysis bound to each edge. Return no partial results on failure.
4. Run the same search from the command, report and chart. Verify supplied windows remain unverified. Replay the full step sweep, match by positive overlap, count misses, extras, splits and merges separately, and compare only one-to-one boundaries. Check generated metadata, native and WASM gates before committing.

### Independent comparison protocol

Use the same historical input elements, zero polar motion, UT1−UTC = 0, a WGS84 site at 35.426° N, 116.890° W, 1.0 km ellipsoidal height and a geometric elevation cutoff of 10°. Cover the 7-day ISS example and the first 3 and 2 days of the published 00005 and 06251 cases. Outside the product, run [sgp4 2.25](https://pypi.org/project/sgp4/2.25/) with WGS72, ERFA GMST82 and WGS84 geodetic conversion. Bracket independently on two 1 s grids offset by 0.5 s and solve with [Brent’s method](https://docs.scipy.org/doc/scipy/reference/generated/scipy.optimize.brentq.html) to 1 µs. Require the two searches to agree within 2 µs. Check 300/120/60/30/10/5 s at 0.05 s and 30 s at 0.5 s. Require one-to-one matching and errors within the requested tolerance for the adaptive cases. Report exceptions without adjusting thresholds. These are independent numerical implementations of a shared model. No tracking observations are involved.

### Event comparison results

For 25544 use the demo epoch 2026-11-08T00:00:00Z. For the published cases set the epoch as above and create Goldstone at the specified coordinates. Pass startMinutes = 0 and stopMinutes = 10080, 4320 or 2880 respectively. Changing the epoch leaves the analysis start unchanged. The first historical replay omitted the bounds and used the wrong start. It was excluded and repeated. Check TAI bounds, EOP, TLE SHA-256, model and cutoff in every reply.

The external calculation used PyERFA 2.0.1.5, SciPy 1.17.1 and NumPy 2.4.6. Convert TEME with GMST82, subtract the geodetic site position, project the unit topocentric vector on the ellipsoid normal and solve for equality with sin(10°). Both grids included the endpoints. Across all three cases the largest absolute phase difference was 2.348e−7 s. The table reports the adaptive solver against the unshifted roots.

| Object | Reference windows | Matched across seven runs | Missing / extra / split / merged | Max edge error at 0.05 s (s) | Max edge error at 0.5 s (s) |
|---|---:|---:|---|---:|---:|
| 25544 | 28 | 196 | 0 / 0 / 0 / 0 | 0.01949534 | 0.22642998 |
| 00005 | 17 | 119 | 0 / 0 / 0 / 0 | 0.01840390 | 0.22944650 |
| 06251 | 8 | 56 | 0 / 0 / 0 / 0 | 0.01930263 | 0.22056747 |

The 53 distinct windows give 371 repeated matches across settings. At 300 s and 0.05 s, fixed sampling missed two ISS windows with no extras, splits or merges. Both other cases matched. The adaptive run for ISS used 19,779 evaluations (17,202 discovery probes and 560 refinement probes in addition to 2,017 grid points). Maximum discovery gap was 37.5 s. Fixed mode used 2,693 evaluations. The two recovered crossings span 117156.448219–117298.172216 s and 373523.898305–373781.890847 s by independent calculation. Replay them with `cargo test -p stkcraft-engine access_events_recover_two`.

Run `cargo test -p stkcraft-access events_` for the analytic and failure cases. At a range of 35,786 km a 0.1 km/s transverse tangent previously gave 0.011901855 s of spurious visibility. A rotated 35,785 km tangent still produced 0.380859375 s with an intermediate fix. [Compensated products and summation](https://ogilab.w.waseda.jp/ogita/math/doc/2005_OgRuOi.pdf#page=19) near the range threshold removed both artifacts and preserved constant equality in the tests. Other tests cover a sustained single-grid hit, discontinuous direction, simultaneous failures, a short gap, coverage loss, decimal rounding at the end and both runtime limits. No field measurements or STK comparisons were used. These tests cannot exclude events missed by both searches.

## P1b/P3 ephemeris exchange · implementation order

1. Check the local manifest for CCSDS 502.0-B-3, 505.0-B-3 and 301.0-B-4. Use [STK external ephemerides](https://help.agi.com/stk/Content/stk/veh_propagator_external.htm) to identify workflows. Check the original bytes of the [NASA ISS trajectory products](https://www.nasa.gov/general/spaceflight-nasa-gov-has-been-retired/) before interpretation. Exclude truncated downloads. Reproduce failures at f7a67c5.
2. Read OEM KVN and the supported NDM/XML subset into the same model. Check version, object, epochs, section boundaries and units. Distinguish syntax, unsupported options, missing interpolation and external dependencies. No automatic network use or implicit unit conversion.
3. Keep original samples available without a method. Off-node evaluation requires a declared method or an explicit user choice for omitted metadata. Preserve the choice separately from the source digest, including undo and reopen. Prohibit silent replacement of declared methods, extrapolation and analysis across known gaps.
4. Check actual samples against independent parsing, time conversion and rotation. Compare explicitly selected cubic Hermite at interior times with an independent calculation. Set numerical implementation limits before comparison at 1e−7 km and 1e−9 km/s per component. Do not infer physical accuracy. Verify preservation of original bytes, project replay, diagnostics, native and WASM checks. Record unsupported cases.

### OEM measurement and reproduction

**Inputs and scope.** Verified the local SHA-256 manifest entries for [502.0-B-3 §5](https://ccsds.org/Pubs/502x0b3e1.pdf), [505.0-B-3](https://ccsds.org/Pubs/505x0b3e2.pdf) and [301.0-B-4](https://ccsds.org/Pubs/301x0b4e1.pdf). Both public NASA ISS products were created at 2026-12-18 16:54:39.482 UTC and cover 2026-12-18 12:00 to 2027-01-02 12:00 UTC in Earth-centered EME2000. They describe the same trajectory and provide no independent physical observations.

| OEM 2.0 | bytes | SHA-256 |
|---|---:|---|
| [KVN](https://nasa-public-data.s3.amazonaws.com/iss-coords/current/ISS_OEM/ISS.OEM_J2K_EPH.txt) | 717431 | `ffc7214b2db8a0b8560c06094478f857a6eed5d98293e9993070e0b84c17c183` |
| [XML](https://nasa-public-data.s3.amazonaws.com/iss-coords/current/ISS_OEM/ISS.OEM_J2K_EPH.xml) | 2902378 | `d520a15e974a8cc4b5ede06ff0fb8f51dc50002115e60d8841f75a12c42e5aad` |

The URLs rotate. Point `STKCRAFT_ISS_OEM_KVN` and `STKCRAFT_ISS_OEM_XML` at retained originals and run `cargo test -p stkcraft-engine --lib pinned_iss_oem -- --ignored --nocapture`. Missing, truncated or mismatched inputs fail. No originals are committed. Baseline f7a67c5 rejected KVN for missing interpolation and attempted to parse XML as KVN.

**Results.** Each product contains 5,403 epochs with two 60 s, two 180 s and 5,398 240 s steps. Independently parse KVN and XML. Use ERFA `dat` to convert UTC epochs to TAI and the frame bias matrix from `bp00` to rotate positions and velocities to ICRF. Save, reopen and query `object.state` for every epoch. Defaults accepted all 5,403 nodes and rejected all 5,402 midpoints. Compare explicitly selected cubic Hermite with SciPy `CubicHermiteSpline` and its derivative. Both encodings yielded the following upper bounds rounded up.

| Per encoding | Epochs | TAI mismatches | Max position component difference km | Max velocity component difference km/s |
|---|---:|---:|---:|---:|
| Source nodes | 5403 | 0 | 9.095e−13 | 8.882e−16 |
| Midpoints | 5402 | 0 | 3.477e−10 | 4.354e−12 |

An additional Rust test uses closed-form cubic midpoint identities. Maximum differences were below 9.095e−13 km and 3.553e−15 km/s. Stress cases cover degree 63 Lagrange at the first midpoint and degree 63 Hermite 1 ms before the end. The latter produced a severely unstable finite value despite a basis weight check. After adding a reversed-time evaluation, both cases return `ill_conditioned`. There is no implicit degree reduction.

**Losses and limits.** Both KVN and XML round trips preserved modeled fields and original hashes. Both separately serialized OEM 3.0 XML documents passed offline validation with the [SANA unqualified 4.0.0 master schema](https://sanaregistry.org/r/ndmxml_unqualified/) and its imports. NASA 2.0 inputs were not checked against a 2.0 schema. See [OEM evaluation](../../coordinate-systems.md#ccsds-oem-evaluation) for losses including comments, envelope and numeric spelling. These tests check implementation consistency. Prediction accuracy and agreement with a live STK instance remain `unverified`.

## P2a Local access and report execution

1. Preserve the preceding native build. Establish a two-connection baseline with the same verified NASA ISS OEM and ILRS Yarragadee coordinates. Record interval, step, tolerance, EOP, elapsed time, process memory and a second connection's independent state query. Use [STK access updates](https://help.agi.com/stk/13.1.0/Content/stk/AccessBehaviors.htm) as a dependency reference. This stage rejects obsolete results and requires explicit recomputation.
2. Freeze read-only inputs for existing access, report and chart commands in the engine. Admit one snapshot per engine. Reuse registered commands, parameter checks, source verification and numerical code. Check cancellation at state evaluations. Stage output beside its destination and check session, revision, sources and cancellation before publishing. Preserve existing files on failure.
3. Return immediately from native panel submissions. Show work and cancellation. Invalidate tasks when their inputs change. Compute outside the engine lock on control connection threads, preserving request order per connection. Retain a synchronous WASM path. Reconnect tests cover fresh requests only. Jobs do not persist across processes.
4. Check replacement, undo, errors, cancellation, capacity recovery and file protection before comparing outputs, errors, latency and memory on identical real inputs. Fixtures only exercise software invariants. Record the environment and untested scope. Run all gates before timeline and table work.

### P2a measurements

**Inputs and method.** Native Windows x64 debug builds, Core Ultra X7 358H, Rust 1.99.1, DEBUG logging off. Compare `9b0751c` with this iteration after adding file conflict and timeout checks. Both use the default resource search paths. Use the NASA ISS XML above with SHA-256 starting `d520a15e` and the 2026-12-18 12:00 UTC epoch. Retain the exact-sample object and explicitly select cubic Hermite on a second object. Use [ILRS Yarragadee site data](https://ilrs.gsfc.nasa.gov/network/stations/active/YARL_station_info.html) at latitude −29.0464°, longitude 115.3467° and reported elevation 244 m converted to 0.244 km. No height datum correction. Apply line of sight only to the continuous object over 0–1440 TAI minutes, fixed 5 s grid, 0.1 s tolerance, zero EOP.

Start the local control server, load the project and add the station. Wait 20 s, check the epoch ICRF state and warm up with a one-minute interval. For each trial submit `access.compute` on a fresh connection. About 60 ms later request the same `object.state` on another connection and require equality with the initial state. Client monotonic timings include connection, serialization and scheduling. One process and five pairs of requests per build. No statistical inference.

| Metric | Baseline | With output guards |
|---|---:|---:|
| Median state request (min–max), ms | 1174.581 (1124.672–1234.956) | 23.706 (17.305–36.450) |
| Median time for both requests to finish, ms | 1236.893 | 1123.726 |
| Process peak working set through trial 5, MiB | 403.2 | 409.3 |

A pilot build measured 7.659 ms median state latency and 421.5 MiB peak working set. Its measurements were kept separate. Working sets include graphics, so the difference cannot be attributed solely to scheduling. Both versions returned identical access JSON, recomputed CSV reports, SVG digests and zero-step errors. Each found six windows in 17,353 event evaluations. CLI and headless engine access output matched. The only difference from desktop control was `stateContext.loadedKernelSetSha256`, as the desktop loaded managed kernels. Scene replacement and disconnect followed by reconnect preserved an existing CSV. A fresh computation returned the same windows.

**Separate timings.** Five headless runs on the same XML and settings yielded median snapshot, execution and in-memory publication times of 42 µs, 1164.497 ms and 8 µs. Ten threaded submissions polled until 1,000 state calls and requested cancellation. Median submission took 166 µs. Median request-to-acknowledgment was 123.5 µs (79–201 µs). These are busy-polled local API timings. UI repaint and first-frame latency, filesystem tail latency, live browser behavior and numerical agreement with STK remain unmeasured. There is no waiting queue. Competing submissions are rejected. The six windows are computed results without independent accuracy or observational validation.

**Read-only sources and direct edits.** Review reproduced two additional failures. A report could target a loaded kernel or bound GM file, and Rust callers could edit public fields in place without changing the command revision. Project saves, reports, charts, panel and control-channel scene PNG exports and both desktop screenshot commands now check loaded kernels and bound PCKs, including original files and hard links. Digest checks read only the requested destination and never follow project-supplied binding paths. Matching the size of a large loaded kernel can make hashing expensive. Publication compares the frozen scenario contents again. Interactive edits should still go through commands.

With isolated copies of DE440s and the GM PCK, project, report and chart outputs were refused at both original names and hard links in all 12 cases. SHA-256 digests were unchanged. Both `--screenshot` and `--ui-screenshot` rejected PNG hard links to DE440s and `naif0012.tls`. Each of these four checks verified the exit status, specific error and source digest. Both positive controls produced PNG files. The headless positive control used a built-in scenario without external kernels. With only DE440s and the LSK loaded, a separate Mars state incompatibility caused a refusal which did not count as a successful guard check. Window captures and resize intermediates are limited to 16,777,216 pixels and 16,384 pixels per side.

Repeating the procedure after the source and scenario guards, before the two screenshot fixes, measured 39.202 ms median state latency across five requests (19.667–147.531 ms), 1087.801 ms median time for both requests and 413.5 MiB peak working set. Headless medians were 37 µs for snapshot, 866.895 ms for execution and 12 µs for publication. Threaded submission and cancellation acknowledgment medians were 153.5 µs and 93.5 µs. Output consistency findings held. Timings are retained separately per build.

## P2b plan for the timeline and numerical table

1. **Reproduce the time control discrepancy.** The Time slider writes `engine.minutes` directly while the access interval list seeks through `time.set`. Test negative offsets, intervals spanning epoch, short scenarios, seeks during playback and scenario replacement before unifying command and pause behavior. Keep signed TAI minutes internally and respect the scenario clock on display.
2. **Show one read-only result.** Use [STK Timeline View](https://help.agi.com/stk/Content/gettingstarted/GetStart_7_TimelineView.htm) as a reference for interval and playback interaction. Start with the scenario span, current time and current pair. Project intervals from a valid `AccessRun`. Distinguish stale, absent and successful empty runs. Keep intervals narrower than one pixel selectable without deriving event boundaries from painted widths.
3. **Connect the numerical table and automation.** Refer to [STK access reports and graphs](https://help.agi.com/stk/Content/training/L1_AccessReports.htm). List start, stop and duration per interval. Seek and export from the same unrounded boundaries. Compare control responses, reports and selected rows. Mark missing boundary causes explicitly. Include multiple tracks in this step as requested. Validate automatic recomputation separately.
4. **Verify in order.** Exercise interaction and invalidation on isolated inputs. Recompute with the same ISS XML digest, station, span, EOP, step and tolerance. Compare individual windows and record missing or extra intervals, boundary differences and interaction latency. Capture native Chinese and English views. Use these checks as implementation consistency evidence only.

## P2b track verification

### Comparing pairs

1. Open View → Timeline or use the toolbar clock. Select a destination satellite and filters in Access. All stations → satellite name computes and pins each station in turn. With no destination the button uses the tree selection if it is a satellite, then the first satellite. You can also compute and pin individual pairs.
2. Following [Premiere navigation](https://helpx.adobe.com/uk/premiere/desktop/edit-projects/change-clip-sequence/navigation-controls-in-the-timeline.html) and [Final Cut Pro clip display](https://support.apple.com/en-ie/guide/final-cut-pro/verb8e5d346/mac), all tracks share a ruler, playhead and viewport. Drag headers or use the arrows to reorder. Toggle the eye to hide graphics. Hover a header to inspect filters. Change row height, zoom with plus and minus, or pan in the overview. Seeking outside the viewport brings the playhead back into view.
3. Click a clip for its midpoint, scrub the ruler or select a start or stop cell for the original boundary. The row number also seeks to the exact midpoint. Scrubbing cannot edit event times. Both map and timeline use the full scenario extent. Boundary explanations refer to the rejected sample outside a pass. Missing evidence is marked explicitly.
4. The selected result drives the table, 2D and 3D connections and linked reports. Hiding graphics leaves the data available. Closing the timeline returns to the editor result. Switching sources invalidates stale previews and pending reports. Switching tracks or replacing the scene during a press cannot transfer that action to the new result.

Computed results last for one session. P2c below persists definitions. Allow up to eight pins with 20,000 intervals in total plus the live result. Batch analysis skips equivalent pins. Failure or cancellation stops further submissions and retains completed, valid tracks. Recompute after changes to the scenario, analysis span, applied sampling or data sources. Rust hosts should use commands for edits. Direct writes to public fields may bypass revision tracking. Each native station runs as a background job. Each WASM job runs synchronously.

### Inputs and results

Use the NASA ISS XML above with SHA-256 starting `d520a15e` and explicit cubic Hermite. The epoch is 2026-12-18 12:00 UTC. Evaluate 0 through 1440 TAI minutes after epoch. Setting the epoch with `scenario.set` leaves the analysis start unchanged. Supply the same interval explicitly in TCP access requests via `startMinutes` and `stopMinutes` and in reports via `fromMinutes` and `toMinutes`. Add only the line-of-sight constraint, retain station masks and use zero EOP, 5 s steps and 0.1 s refinement tolerance. Use approximate ILRS locations, north and east positive, converting published elevations from m to km without datum correction.

| Site and source | Latitude ° | Longitude ° | Height km | Windows | Fixed evaluations | Adaptive evaluations |
|---|---:|---:|---:|---:|---:|---:|
| [YARL](https://ilrs.gsfc.nasa.gov/network/stations/active/YARL_station_info.html) | −29.0464 | 115.3467 | 0.244 | 6 | 17353 | 17611 |
| [GRZL](https://ilrs.gsfc.nasa.gov/network/stations/active/GRZL_station_info.html) | 47.0671 | 15.4933 | 0.5394 | 6 | 17353 | 17611 |
| [GODL](https://ilrs.gsfc.nasa.gov/network/stations/active/GODL_general.html) | 39.0206 | −76.82770 | 0.019184 | 6 | 17353 | 17605 |

Set `STKCRAFT_ISS_OEM_XML` to a read-only file matching the digest. Run `cargo test -p stkcraft-ui-egui --lib timeline_iss_checks -- --ignored --nocapture`. The test names the continuous object `Cubic`. Separate native screenshots show a single continuous object named `ISS` using the same product. Inspected Chinese dark and English light output. Analytic previews for other bodies in these screenshots have incomplete trajectories.

- Match by positive overlap per station, comparing UI intervals with fixed and adaptive TCP results separately. Both matched all 18 one to one with zero missing, extra, split or merged windows. Maximum absolute start or stop difference was 0 s. CSV numerical rows matched. Recomputing adds a zero EOP warning absent from supplied-window reports.
- Press and release on the start, midpoint and end of each interval in egui. All 54 actions paused at the requested offset. In one native debug run the combined two-frame median was 4317 µs with range 2471–5784 µs. This excludes GPU presentation and human reaction time.
- These comparisons check consistency across interfaces of one implementation. No observed passes or STK measurements were used. Zero EOP and approximate sites limit physical accuracy. Refinement tolerance cannot establish discovery of every short window. Synthetic interaction cases only test software behavior.

## P2c plan for named timeline views and project replay

1. Follow the [STK content and time view workflow](https://help.agi.com/stk/Content/gettingstarted/GetStart_7_TimelineView.htm). Reproduce loss on reopening first. Add optional views to schema 14 with stable endpoint IDs, filters, order, visibility, color slots, selection and relative viewport. Exclude computed windows and events.
2. Register save, list, delete and recompute commands. Exercise renaming, cascading deletion, name reuse, undo, redo, malformed data and empty views. Metadata edits preserve physical inputs. Loading a project never submits work.
3. Use cancellable analysis. Recompute on explicit request with current scenario inputs and verified sources. Publish only a complete, current result. Reject partial updates on failure, cancellation, scenario replacement or a changed definition.
4. Replay the digest-pinned NASA ISS ephemeris and three station definitions above. Compare tracks, events and CSV after reopening in the UI and control channel. Check missing-source refusal and native screenshots in both languages. Report only measured results.

### P2c replay verification

Pin tracks on the docked timeline. Open Views, enter a name, choose Save view and save the project. After reopening, select a definition in Views → Saved views and choose Recompute view. The eye toggles drawing. To keep edits to order, selection or zoom, choose Update view and save the project. An unpinned live result stays out of the definition. Successful replay replaces the current rows and clears the live result. Events and playhead position are transient.

- The [engine regression](../../../../crates/engine/tests/timeline_views.rs) first failed on the missing command. It covers round trips, rename, deletion, name reuse, undo, redo, cancellation, stale publication, bounds and injected data. Definitions contain no intervals. A project without views gains no new field.
- The [native panel regression](../../../../crates/ui-egui/src/unit_tests/timeline_tests.rs) uses the same NASA XML, three stations, cubic Hermite and zero EOP as P2b. Set `STKCRAFT_ISS_OEM_XML` to the source with that digest and run `cargo test -p stkcraft-ui-egui --lib timeline_iss_checks -- --ignored --nocapture`. On a private copy, move GODL up, hide and select it, switch to compact rows and zoom to 2×. A fresh engine opened the saved project without computing. Explicit replay restored YARL, GODL, GRZL in that order and the selected row. Each had six intervals. All 36 endpoints and all three CSV data sections matched exactly. Checked GODL event details. Removing the private source copy preserved the definition on reopening and caused replay to return an OEM error.
- A separate authenticated local control session opened the full-span view, created a second definition, removed the first, saved as a new project, cleared the scenario and reopened it. All three results matched individual `access.compute` JSON responses including events and provenance. Compared all 18 intervals, CSV values and the zero EOP warning. Inspected Chinese dark and English light native screenshots. This checks reproducibility. Errors against observations and STK numerical differences remain unmeasured.

## P2d plan for object and track selection

1. Consult the [STK Object Browser](https://help.agi.com/stk/Content/gettingstarted/GetStart_ObjectBrowser.htm) for object properties and [Timeline View](https://help.agi.com/stk/Content/gettingstarted/GetStart_7_TimelineView.htm) for interval rows. Reproduce separate selections in the tree, legend, map, globe and timeline, name reuse and stale linked report issues. Distinguish object selection from directed access.
2. Track the open document and persistent object ID. Check identity across rename and undo. Clear on deletion or replacement. Group by parent ID. Pick only drawn, resolved objects on the map. Ignore labels, cities and trajectory samples.
3. With the timeline open, retain a matching track or select the sole match. Require an explicit choice for multiple or missing matches. Select the source on a track click, offer destination selection and keyboard navigation. Check properties, overlays, reports and cancellation. Preserve the scene, time, filters and ephemeris.
4. Repeat the NASA ISS XML three-station and missing-source checks. Compare selected rows, CSV, time and sources. Check GPU-free panels, native dark and light screenshots in two languages and the full quality gate. Keep STK measurement separate.
5. The first native capture showed the floating tree covering the zero-EOP warning. Dock the tree and inspector beside the canvas on wide timeline workspaces. Show mission objects before the body catalog. Check narrower layouts, scaling and panels without a GPU.

### P2d selection verification

- With the timeline open, click a track header to select the source. Use the buttons above the interval table to select either endpoint. Cycle through tracks with `Alt+↑` or `Alt+↓` outside text editing. Double-click a tree object for properties. At 1,024 logical pixels of workspace width the open side panels dock outside the canvas. Mission objects precede the catalog. Sensors group under their hosts by ID. Narrow workspaces retain floating panels.
- [Selection](../../../../crates/ui-egui/src/selection.rs) follows an object ID within the open document. A station or satellite keeps the current related track or switches to its only match. An unresolved choice suppresses the linked report and line. Hidden tracks remain inspectable. Use the tree to distinguish overlapping map markers. Closing the timeline restores the live Access result. No project fields were added.
- [Panel tests](../../../../crates/ui-egui/src/unit_tests/timeline_tests.rs) first reproduced a selection mismatch, stale replay overriding a pick and edits reaching same-name replacements. Regressions cover undo and redo, document replacement, delete and rename confirmations, property drafts, delayed reports, 3D projection picking without a GPU and keyboard navigation. Checked 1280×800 and 900×700 logical pixels at pixel ratios of 1 and 1.5. Narrow layout assertions cover track visibility only. The demo scenario tests interaction only.
- Repeat the ISS command above with the same digest and stations. After reopening and recomputing, click YARL, GODL and GRZL in turn. From another track, reselect each site via the tree, legend and 2D map. All nine checks matched properties, scene selection and the ordered pair without moving the clock or changing the scene revision. Three linked CSVs matched. Checked the map PNG signature and independently exercised the local authenticated control path for 18 intervals. The explicit `STKCRAFT_UI_STATE=timeline-selection` capture preset opens the side panels and recomputes the first stored view. Normal open still requires explicit replay. The P2b interpolation assumptions, zero EOP and model limitations apply. The headless 3D test checks projection and picking only. External accuracy and STK differences remain `unverified`.

## P2e implementation plan for combined tracks and access gaps

1. Consult STK [Access Gaps](https://help.agi.com/stk/SubSystems/dataProviders/Content/html/dataProviders/Access_Gaps.htm) and [merged time components](https://help.agi.com/stk/Content/training/AnalysisWB_Time.htm). Reproduce the absence of a combined result. Explicitly include gaps at both analysis limits. Distinguish a solved empty track from missing data.
2. Build a shared numeric table. Group original boundaries by time over one TAI range to find any, all and no matching tracks. Touching spans leave no positive gap. Never fill short gaps using display precision or solver tolerance. Check inputs, bounds, revision, provenance and units.
3. Extend `timeline.compute` with a machine-readable report. Use the same algorithm for three derived read-only timeline lanes, exact seeking, a table and CSV. Use pinned tracks only, independent of visibility and zoom. Invalidate stale results and gestures.
4. Check analytical sets, then repeat the NASA XML and ILRS case. Merge raw windows independently and compare UI, control, CSV, total span, unchanged input tracks and missing-source refusal. Check both themes and languages and run the quality gates. Report STK measurement and unverified accuracy separately.

### P2e interval verification

- In View → Timeline, pin completed results or explicitly recompute a named view. Choose Combine tracks to add three read-only rows on the same ruler. Any track, All tracks and Access gaps share the playhead, with gaps selected initially. Select a row for its table, a clip for its midpoint, or a start or end cell for the original boundary. Copy CSV copies all three groups, omitting data rows for empty groups. Reselect an input track for its linked report or to unpin it. Screenshot preset `STKCRAFT_UI_STATE=timeline-intervals` recomputes the first view and displays the combination.
- The [interval table](../../../../crates/report/src/intervals.rs) uses the full analysis period, a common TAI epoch and every pin including hidden pins. Unpinned results are excluded. Limits are eight tracks and 20,000 input windows in total. Sort raw minute offsets and group all changes at each distinct instant, retaining positive durations. Touching windows produce neither a gap nor an instantaneous intersection. The complement includes leading and trailing gaps. Keep gaps even below solver tolerance, subject to the uncertainty in their endpoints. Use compensated summation in seconds and take the first longest interval on ties. Require at least one pin. A successfully solved empty track is valid.
- The [engine](../../../../crates/engine/src/intervals.rs) checks project revision, ordered endpoint IDs, times, Earth orientation, kernels, sampling, tolerance and event boundaries. Invalidate the combination when the input set or scene expires. Order, visibility and zoom leave results unchanged. `stateContext.access.contextSha256` identifies the solve context before appending event details. The additive `timeline.compute` field `intervalReport` uses `algorithm=interval-set-v1`. Its `sourceSetSha256` covers epoch, range and sorted endpoint IDs with their context hashes. This supports provenance only. For each of `any`, `all` and `gaps`, return `windows`, `count`, `totalSeconds` and a one-based `longestNumber` (null for empty sets). No derived results are saved in the project.
- Run `cargo test -p stkcraft-report --lib intervals::` for all 4,096 subsets across three tracks and four adjacent cells, touching and nested windows, tiny gaps, invalid inputs and budgets. These check set logic only. Run `cargo test -p stkcraft-engine --test timeline_views` for replaced timestamps, changed windows at equal count, reordering and invalidation. Panel tests cover unpinning while on a combined row and rejection with missing data.
- Repeat the P2b `STKCRAFT_ISS_OEM_XML` command using the same NASA ISS XML digest, three sites, cubic Hermite interpolation and line of sight. Start at 2026-12-18 12:00 UTC for 1,440 TAI minutes, zero EOP, 5 s steps and 0.1 s refinement tolerance. The reopened panel with GODL hidden and the native control channel returned the values below. Their project-local object IDs differ, hence different source set hashes. Independently merge windows in start order, intersect pairwise and walk the complement from the analysis start. Check all intervals, durations, longest entries, 37 data rows copied from the panel and three seeks on the first gap. Union and gaps sum to 86,400 s within 10⁻⁹ s. This checks arithmetic only.

| Three-site result | Count | Total / s | Longest / s |
|---|---:|---:|---:|
| At least one | 18 | 10262.8125 | 659.375 |
| All three | 0 | 0 | — |
| None | 19 | 76137.1875 | 28610.390625 (no. 7) |

Separately compare GODL → ISS line of sight with the same condition plus a minimum elevation of 10°. Both the independent pairwise intersection and native control returned six intervals totaling about 1721.094 s. The 10° threshold is a test choice for a nonempty intersection. It carries no claim about actual station settings. These comparisons check consistency for the windows found. Finite sampling can miss passes. Station heights have no datum correction. External pass timing and STK differences remain `unverified`.

## P2f implementation plan for local horizontal AER

1. Check [STK AER axes](https://help.agi.com/stk/SubSystems/dataProviders/Content/html/dataProviders/AER_Data.htm) and [ESA Navipedia, ECEF and ENU, equations 6–10](https://gssc.esa.int/navipedia/index.php/Transformations_between_ECEF_and_ENU_coordinates). First reproduce missing reports and timeline linkage. Limit the observer to an Earth facility, target or their mounted sensor. Document geometry and undefined values.
2. Register and independently test the formula. Resolve both endpoint states at the same TAI instant with the same mission snapshot as access. Sample each computed interval from its own start through its exact end with explicit row and precision limits. Reject user-supplied windows and missing sources.
3. Build numeric rows, text, CSV and plots from the same samples. Publish through the existing report commands with units, epoch, data lineage and model limitations. Link a raw timeline track to its report, preserving filters. Reject expired results, seeks and export requests. Never join gaps or interpolate across azimuth wrap.
4. Use analytic geometry to test the mathematics. Recompute the pinned NASA ISS XML with ILRS sites and compare independent projections, raw samples, saved rows, plots and seeks. Check empty and missing data, both native themes and languages, command metadata, WASM and the project gates. Keep STK error and external accuracy separate.

### P2f AER verification

- Select a computed ground station → satellite track and choose AER. Three rows share the time axis. Click a point or a table row to seek to its original time. Use Focus interval inside a pass. Changing stations, cadence or source validity expires the preview. Combined rows have no single observer.
- Use `kind: "aer"` with `report.generate` or `report.chart`. Pass `from`, `to` and the original access options. Both recompute on one snapshot and reject supplied windows. Pass `expectedContextSha256` to check access identity. The default `sampleSeconds` is 60, independent of the search step. Start a new grid at each window start and include the returned end exactly. Limit the whole table to 10,000 rows. JSON `samples` gives window number, TAI minutes from epoch, degrees and km. Azimuth is clockwise from north. Vertical directions have null azimuth or an empty cell. Only TXT and CSV allow empty tables.
- [Formula tests](../../../../crates/mathlib/src/formulas/access.rs) cover cardinal directions, quadrants, vertical and degenerate input. Up is the ellipsoid normal. Use the P2b NASA ISS XML digest and site coordinates with the P2e span, cubic Hermite, zero EOP, 5 s search step and 0.1 s refinement tolerance. Point `STKCRAFT_ISS_OEM_XML` at the matching original. Run `cargo test -p stkcraft-ui-egui --lib timeline_iss_checks -- --ignored --nocapture`. After reopening, check the [native panel](../../../../crates/ui-egui/src/unit_tests/timeline_tests.rs) by seeking from the first row and second profile point at each station.

| Station → ISS | Windows | Samples | SVG points | SVG segments | Azimuth breaks (step above 180°) |
|---|---:|---:|---:|---:|---:|
| YARL | 6 | 59 | 177 | 157 | 2 |
| GRZL | 6 | 68 | 204 | 183 | 3 |
| GODL | 6 | 69 | 207 | 185 | 4 |

- Request 392 ECEF endpoint states over authenticated local control. Independently evaluate azimuth from the horizontal angle and east sign, elevation from the arcsine of the vertical projection, and range by point separation. All 196 control rows matched the panel and CSV numerically. Maximum absolute projection differences were approximately 2.56×10⁻¹³°, 1.42×10⁻¹⁴° and 6.82×10⁻¹³ km. Check all SVG points, both ends of every segment, PNG dimensions and the colors at all 588 PNG point centers. Compare object IDs and digests within each project. The old JSON reader shifted YARL's 247.59049479166666 minutes by one floating-point interval. Every request kept the original minutes with round-trip parsing.
- This tests projection and representation on shared input states. Preserve small negative elevations at refined edges. Finite search can miss passes. No height datum correction, light time, aberration or refraction. External accuracy is `unverified` without observations or STK comparisons.

## P2g implementation plan for orbit reports and tracks

1. Distinguish position and velocity components using the [STK satellite data providers](https://help.agi.com/stk/Subsystems/dataProviders/Content/html/Satellite.htm). Existing reports split the span into ten intervals and round time and position to three decimal places and velocity to six. Charts parse those strings and two other paths rebuild the grid. Test subsecond precision loss, partial steps, limits and seeking first.
2. Use one mission snapshot for bounded geocentric ICRF samples. Verify origin, host, scale, units and provenance. Check both endpoint dependencies first and reuse the results. Support explicit second steps from the start and retain the exact stop. Keep ten intervals by default. Reject unresolved times, excess rows, unavailable inputs and gaps.
3. Use numeric samples across reports, plots, CLI and UI. Switch between three synchronized position or velocity lanes and seek by original times. Expire stale previews. Continue to reject exports that cannot preserve required provenance. Keep geocentric states distinct from body-relative coordinates.
4. Check nodes and interpolated epochs against the pinned NASA ISS XML. Check file round trips, chart geometry and seeking. Record limitations, inspect both UI languages and run the full gate including WASM.

### P2g orbit report verification

- Choose ICRF in the timeline. Prefer the satellite selected in the tree (the first satellite at startup), then the only satellite endpoint on the current track. With neither a satellite selection nor a track, select automatically only for a single satellite. Manual reports accept an explicit target. Switch position and velocity in the panel or timeline without replacing samples. Each set of three lanes shares symmetric limits at the largest absolute component. Seek by original TAI time from either table or plot. The automatic interval displays effective seconds and limits preview density. Excess manual requests fail.
- The [report layer](../../../../crates/report/src/orbit.rs) validates the grid and resolves endpoints and interior states on one mission snapshot. Use geocentric ICRF, TAI minutes, km and km/s. Resolve each endpoint only once. Index explicit steps from the start and retain the exact stop. Keep the default 11 rows. State context, GM annotations, exports and tracks use the recorded times. Decimal cells round-trip. Geocentric results for objects around other bodies differ from host-centered states.
- [Native regression](../../../../crates/ui-egui/src/unit_tests/timeline_tests.rs) uses the P2b NASA ISS XML. Point `STKCRAFT_ISS_OEM_XML` at the original with digest `d520a15e974a8cc4b5ede06ff0fb8f51dc50002115e60d8841f75a12c42e5aad` and run `cargo test -p stkcraft-ui-egui --lib timeline_orbit_iss -- --ignored --nocapture`. Start at 2026-12-18 12:00 UTC for one day. Table, position and velocity clicks reached minutes 1, 137 and 247 respectively. Switching components kept the playhead and samples. The native panel and control channel matched at all 1,441 times across all six components.
- Independently read the same 5,403 EME2000 samples. ERFA 2.0.1.5 `bp00` supplies the frame bias. Rotate original nodes directly. For intermediate times use [SciPy 1.17.1](https://docs.scipy.org/doc/scipy/reference/generated/scipy.interpolate.CubicHermiteSpline.html) to recompute the explicitly selected cubic Hermite polynomial and its first derivative in source axes before rotation. Retain the P2b numerical tolerances of 10⁻⁷ km and 10⁻⁹ km/s. The table gives maximum absolute component differences on shared inputs.

| TAI minute span | Step | Type | Rows | Position km | Velocity km/s |
|---|---:|---|---:|---:|---:|
| 0–1440 | 60 s | Original nodes | 361 | 9.09×10⁻¹³ | 8.88×10⁻¹⁶ |
| 0–1440 | 60 s | Interpolated | 1080 | 1.82×10⁻¹² | 1.08×10⁻¹⁴ |
| 0.00001–61.23456789 | 17.25 s | Interpolated | 214 | 1.82×10⁻¹² | 7.11×10⁻¹⁵ |

- The last step of the second span was 17.0734734 seconds. Both CSV files and velocity SVGs were byte-identical across CLI and control. Recheck all 9,930 points and 9,918 segments in four SVGs, plus 9,930 PNG point centers at 960×580. A separate software test covers repeated labels on short spans. Zero EOP. No measured orbit error or numerical STK comparison. External accuracy remains `unverified`.

## P2h implementation plan for access reports, charts and track selection

1. Use the timing semantics of the [STK interval graph](https://help.agi.com/stk/13.1.0/SubSystems/dataProviders/Content/htmlStyles/Access/Graphs/Access.htm) and [access data provider](https://help.agi.com/stk/SubSystems/dataProviders/Content/html/dataProviders/Access_Data~Access.htm). Retain EOP provenance and TAI epoch. Reproduce the legacy first-to-last-window stretch and loss of provenance on linked reports. Test signed ranges, outer gaps, touching boundaries and short spans.
2. Share unrounded interval numbers, endpoints and durations across access results, tables and charts. Derive covered time and complement via the existing interval algebra. Both lanes use the entire analysis span. Keep exact vector bounds for subpixel intervals. Allow empty reports and keep explicit errors for empty charts. Bound rows, chart dimensions and temporal resolution.
3. For solved tracks rerun the same pair and constraints once in the worker. Compare context digest and raw boundaries. Never classify unchecked supplied windows as recomputed. Guard publication against missing evidence, stale inputs, invalid bounds and target changes. Seek from either column using the shared clock command.
4. With the digest-pinned NASA ISS product and three ILRS sites, compare the solve, linked preview, CLI and control channel. Check exported tables, charts and seeks. Independently project windows and gaps from raw values and verify vector bounds and raster pixels. Document search, tolerance, EOP and external accuracy limits. Check native, WASM, bilingual docs and generated knowledge.
5. Baseline review found that the legacy Rust chart API used the last start as its right bound and could export arbitrary 0–1 axes for object inventories. Add failing tests before fixing both. Without an analysis range, show only the envelope of the windows. Keep TXT/CSV inventory exports, reject unsupported numeric charts and verify existing files remain intact.

### P2h access report verification

**Shared scale.** Use the P2b NASA ISS product for 24 hours from 2026-12-18 12:00 UTC. All three columns of the six GODL CSV rows were identical before and after. The old SVG labelled 87.842 and 1381.266 minutes at the two ends, the first and last starts. The final window continued beyond the axis to 1390.399 minutes. The [access chart](../../../../crates/report/src/access.rs) now covers 0–1440 TAI minutes in both lanes, including about 87.842 and 49.601 minutes of outer gaps. The legacy Rust API lacks analysis bounds and uses only the window envelope. Regressions check the last stop and pixels inside and outside the bar to detect a PNG grid obscuring the data. Object inventories support TXT and CSV only. Empty axes are rejected.

**Provenance and reproduction.** The original XML SHA-256 is `d520a15e974a8cc4b5ede06ff0fb8f51dc50002115e60d8841f75a12c42e5aad`. Use the P2b approximate station positions without height datum correction. Point `STKCRAFT_ISS_OEM_XML` to the original and `STKCRAFT_KERNEL_DIR` to an empty directory. The native test imports the product as Nodes for node-only sampling, then as Cubic with explicit cubic Hermite. Save and reopen a project with the same objects, order, epoch and sites. For the GODL example, replace the CSV options with `--chart svg --width 960 --height 300 --out godl.svg` or equivalent PNG options for charts.

```sh
cargo test -p stkcraft-ui-egui --lib timeline_iss_checks_every_row_against_access_and_csv -- --ignored --nocapture
stkcraft-cli report --scenario replay.stkcraft --kind access --from GODL --to Cubic \
  --constraints-json '["los"]' --step-seconds 5 --tolerance-seconds 0.1 \
  --search-mode adaptive --format csv --out godl.csv
```

- Compare each native `P2H_ISS` record with the control channel for linked CSV, context digest and playhead times after 36 start/stop clicks. CLI and control CSV, SVG and PNG matched byte for byte for each site. Independently derive gaps and project raw times. Check 39 SVG bars and 4,896 pixel positions along two horizontal lines per raster. Access plus gaps totals 86,400 seconds per site.
- Linked requests solve once on a worker and compare raw values and input digest. An early replay request was rejected for a context mismatch of undetermined cause. Repeating with matched external inputs succeeded. Supplied lists alone are unverified. Solved results missing provenance are rejected. The numeric table digest covers version, epoch, span, source class, available context digest and ordered rows. It is an identity check only.
- Application settings were adaptive search, 5 s step, 0.1 s tolerance, line of sight, 0° site mask and default zero EOP. Independently parse all 5,403 EME2000 states with NumPy 2.4.6, SciPy 1.17.1 cubic Hermite and PyERFA 2.0.1.5. Apply the `bp00` frame bias to obtain ICRF. Convert UTC to TT and UT1 with zero UT1−UTC and polar motion. Use IAU 2006/2000A via `c2t06a` for Earth-fixed positions. See [IAU SOFA cookbooks](https://www.iausofa.org/cookbooks).
- Test the dot product of the WGS84 station normal and the vector to the satellite. At these positive heights a ray at or above the horizon cannot enter the convex ellipsoid. Scan 43,201 instants at 2 s spacing. Solve sign changes using [Brent’s method](https://docs.scipy.org/doc/scipy/reference/generated/scipy.optimize.brentq.html) with `xtol=1e-7` seconds. Require positive-duration overlap. The 18 windows matched one to one with zero misses, extras, splits or merges relative to this scan. Durations below are from the application. The last column gives the maximum absolute difference between corresponding endpoints.

| Site | Windows | Gaps | Access / s | Gaps / s | Edge difference / s |
|---|---:|---:|---:|---:|---:|
| YARL | 6 | 7 | 3051.796875 | 83348.203125 | 0.034567 |
| GRZL | 6 | 7 | 3633.671875 | 82766.328125 | 0.037805 |
| GODL | 6 | 7 | 3577.343750 | 82822.656250 | 0.033599 |

Finite grids can miss short events. The implementations share ephemeris, sites and zero EOP assumptions. Real pass accuracy remains `unverified`. No STK comparison was performed.

## P2i implementation plan for shared marks and loop playback

1. Refer to the global ruler, viewport and components in [STK 13.1 Timeline View](https://help.agi.com/stk/13.1.0/Content/gettingstarted/GetStart_7_TimelineView.htm) and the mark controls in [Premiere shortcuts](https://helpx.adobe.com/premiere/desktop/get-started/keyboard-shortcuts/default-keyboard-shortcuts.html). Reproduce the existing whole-scenario playback limitation with key and pointer events first.
2. Share one pair of signed TAI minute marks for the session. Set with I/O, seek with Shift+I/O and use X for the original endpoints of the current station or combined interval. Support reverse Shift-drag on the ruler and snap to visible interval edges. Show the range across lanes, zoom to it, clear, loop, pause and resume. Leave scenario, saved views, solve inputs and reports unchanged.
3. Route controls, shortcuts and palette through UI commands. Guard against text entry, invalid order, bounds, collapsed TAI nanoseconds, stale gestures and replacement. Closing the timeline exits range looping. Discard marks on successful view recomputation and scene revision change.
4. Use P2h NASA XML and ILRS sites to check marking, seeking and wraparound for every window. Read back independently and verify the original values remain intact. Separate software edge cases from accuracy evidence. Review Chinese and English, light and dark themes, function diagnostics, native builds and WASM.

### P2i range and playback verification

The [playback range](../../../../crates/ui-egui/src/timeline/range.rs) is a session tool independent of both the analysis interval and the visible scale. It leaves reports and solved intervals intact.

| Action | Result |
|---|---|
| I, O | Mark the raw TAI minute offset at the playhead. Either end may be set first. Preserve existing marks on invalid order, out-of-bounds time or collapse to one TAI nanosecond |
| Shift+I, Shift+O or click a marked value | Seek to the original endpoint and pause. Display rounding does not affect the seek. Text fields retain keyboard focus |
| X | Mark the selected lane’s interval containing the playhead. Source lanes keep their closed stop convention and combined intervals exclude the stop |
| Shift-drag on the top ruler | Drag in either direction. Drag an existing cap to edit one end. Snap within five UI points of a visible edge using its original value. Otherwise map linearly through the viewport. Satellite states and window times stay fixed |
| Zoom to range, Fit timeline | Change only the visible scale. Station, combined, AER and ICRF tracks share the marks |
| Loop range, Space, Clear marks | Start at the in point and loop up to the exclusive out point. Space pauses or resumes. Toggle looping off to pause. Clearing restores whole-scenario playback. Closing the timeline exits looping but retains session marks |

[UI regressions](../../../../crates/ui-egui/src/unit_tests/timeline_tests.rs) first reproduced Shift-drag scrubbing and missing marks and loops. They cover reverse selection, resizing, signed offsets, stale gestures, text input and track switching. Scene replacement or successful named view replay clears marks. Failed or cancelled replay retains still-valid marks. Marks are transient and excluded from named views. Checked Chinese dark and English light layouts at 8× and full span respectively. The UTC caption avoids the playhead and mark boundaries. Hover for full text when space is limited.

**Reproduction.** Use the P2h inputs, environment and native test command. Read `P2I_ISS` and `P2I_GAP`. At each of 18 station window midpoints press X, seek both endpoints with Shift+I/O, click Loop range and inject two durations plus 0.25 seconds of clock advance at unit speed. After clearing, verify that scene revision, source windows and CSV are unchanged. All 36 seeks matched the original P2h control values and CSV. Convert the exported floating-point operands to exact rational numbers and independently compute the remainder in seconds. The largest absolute difference from the wrapped offset was about 3.64×10⁻¹² seconds against a regression threshold of 10⁻⁸ seconds. This measures arithmetic on these inputs only. It cannot establish timer resolution, frame rate or trajectory accuracy.

Also sort all original station boundaries by time and sweep the count of visible sites. Across 0–1440 minutes the scan gives 19 gaps with no station in view, totalling about 76,137.1875 seconds. Using X on each gap in the reopened named view returned all 38 endpoints unchanged. P2h shared inputs, zero EOP and finite sampling limitations apply. Actual pass accuracy and STK numerical agreement remain `unverified`.

## Later stages and admission criteria

| Order | Deliverable | Evidence required before moving on |
|---|---|---|
| P1b State and events | Match object, host, origin, TAI epoch, frame, model and source digest before adding bounded subdivision | Published vectors or independent closed forms. Report misses, extras, splits, merges and matched boundary errors separately. A 5 s grid is an internal comparator |
| P1b/P3 Exchange | Identify CCSDS number, direction, units and losses per message | Distinguish unsupported, invalid and missing inputs. Check valid and invalid cases and original bytes |
| P2 Computation and UI | Snapshot and cancel before adding timelines, numerical tables and automation. Compute outside locks and check revisions before publishing | No stale results after replacement, cancellation or reconnect. Compare values and errors across entry points. Measure latency and memory |
| P3 Planning | Initial state, propagation, event, impulse, further propagation, save and replay | Reproduce coast trajectory. Verify position continuity and velocity change against an independent calculation |
| P4 Extensions | Verify one satellite at one point before regional coverage and independent link models | Compare unions, intersections, multiplicity and gaps. Distinguish unavailable data from zero coverage. No model marked available without independent tests |

## Revision history

| Date | Change | Summary |
|---|---|---|
| 2026-12-23 | minor | Record P2by shared 3D navigation, Earth-fixed projection replay and follow-up work. |
| 2026-12-27 | minor | Record P2bz module boundaries and first combined calls. |
| 2026-12-27 | minor | P2ca delegates UT1 interpolation to the independent time library. |
| 2026-12-27 | minor | P2cb defines the authorized handoff to an independent space safety service. |
| 2026-12-27 | minor | P2cc consolidates the typed body catalog and central body projections. |
| 2026-12-27 | minor | P2cd schedules the implicit ET handoff under T2. |
| 2026-12-27 | minor | P2ce schedules G2 bounded record integration. |
| 2026-12-23 | minor | Record P2bx replay and shared full-surface workspace checks. |
| 2026-12-23 | minor | Record P2bw complete list evidence and the P2bx internal gap plan. |
| 2026-12-23 | minor | Record P2bv shared schedule validation and the P2bw interval list plan. |
| 2026-12-23 | minor | Record P2bu Web scheduling and plan P2bv shared Rust rows. |
| 2026-12-23 | minor | Record P2bt native schedule verification and plan P2bu Web controls. |
| 2026-12-23 | minor | Record P2bs offset verification and plan P2bt native schedules. |
| 2026-12-23 | minor | Record P2br Web comparison and recovery and plan P2bs fixed offsets. |
| 2026-12-23 | minor | Record P2bq native comparison and plan P2br Web recovery. |
| 2026-12-23 | minor | Record P2bp pair checks and plan P2bq native comparison. |
| 2026-12-23 | minor | Record P2bo web recovery checks and plan P2bp interval differences. |
| 2026-12-23 | minor | Record P2bn native grouping checks and plan P2bo web recovery. |
| 2026-12-23 | minor | Record P2bm grouped response checks and plan P2bn native layers. |
| 2026-12-23 | minor | Record P2bl gap grouping checks and plan the P2bm Rust and MCP index. |
| 2026-12-23 | minor | Record P2bk web selection checks and plan P2bl gap grouping constraints. |
| 2026-12-23 | minor | Record P2bj native selection checks and plan P2bk web controls. |
| 2026-12-23 | minor | Record P2bi interval selection checks and plan P2bj native controls. |
| 2026-12-23 | minor | Record P2bh browser checks and plan P2bi first and last interval selection. |
| 2026-12-23 | minor | Record P2bg native timeline checks and plan P2bh web controls. |
| 2026-12-23 | minor | Record P2bf per-lane duration checks and plan P2bg native timeline controls. |
| 2026-12-23 | minor | Record P2be coverage partition checks and plan P2bf interval duration filtering. |
| 2026-12-23 | minor | Record P2bd single-interval model checks and plan P2be coverage and gap partition checks. |
| 2026-12-23 | minor | Record P2bc duration checks and plan P2bd fixed-width arithmetic checks. |
| 2026-12-23 | minor | Record P2bb response budget tests and plan P2bc duration evidence checks. |
| 2026-12-23 | minor | Record P2ba recovery tests and plan P2bb response limit checks. |
| 2026-12-23 | minor | Record P2az task admission results and plan P2ba recovery checks. |
| 2026-12-21 | major | Record staged delivery, object identity, reference and host checks, external inputs and DE440 results, state provenance, published SGP4 cases and independent access comparisons, NASA ISS OEM verification, local analysis, multitrack playback, named view replay measurements, linked object selection, combined tracks, gaps, local AER, orbit profiles, access reports and shared playback ranges |

## P2j plan for event navigation, stepping and reverse playback

1. Reference [STK animation controls](https://help.agi.com/stk/13.1.0/Content/training/L1_BuildScenarios.htm) for bidirectional playback, stepping and rate, and [Premiere edit navigation](https://helpx.adobe.com/premiere/desktop/get-started/source-and-program-monitor-adjustments/set-in-and-out-points-in-the-source-monitor.html) for track navigation. Reproduce missing keyboard operations on fb84a19. Use the same UI commands from controls, keys and palette. Route discrete seeks through `time.set`.
2. Up/down seek to the nearest strictly earlier/later TAI boundary of the selected source or derived lane. Shift+up/down search visible sources and select the corresponding track and object. Skip hidden sources, duplicates and derived lanes. Visit a common instant once, preferring the selection then display order. Keep Alt+up/down for track selection. No implicit wrap.
3. Left/right step in seconds. J/K/L reverse, pause and play forward. Playback rate and step size are independent of access sampling. Limit discrete moves to the scenario or enabled loop, allowing exact endpoints. Check representability at TAI nanosecond resolution including leap seconds, signed offsets and short ranges. Protect text input and reject stale results.
4. With the P2h pinned ephemeris and three stations, check forward and backward boundary sequences on individual passes, gaps, visible sources and after hiding a site. Independently check steps and reverse wraps against original endpoints, revision and outputs. Run separate software edge cases, DEBUG, native screenshots, WASM and workspace checks.

### P2j navigation verification

[Transport controls](../../../../crates/ui-egui/src/timeline/transport.rs) share the scenario clock. The UI retains the solver’s original minute offsets. TAI nanoseconds determine chronological order and ties. Binary search on the ordered start and stop columns produces at most one candidate per source without copying or sorting a union for each key press.

| Action | Scope and result |
|---|---|
| Up / Down | Strictly earlier or later start or stop on the selected track. Pause after a successful seek. This includes Any, All and Gaps. No wrap at the end |
| Shift+Up / Down | Compare visible source lanes only. Select the chosen lane and its source object. Resolve ties by selection then display order. A hidden pin cannot reappear through its duplicate live result. Combinations still use all pins |
| Alt+Up / Down | Switch lanes without changing time |
| Left / Right | Step by 0.1, 1 (default), 10, 60 or 600 seconds. Use integer nanoseconds and stop at scenario or active loop endpoints. Reject steps outside the current range or when an exact destination cannot be read back |
| J / K / L | Play backward, pause or play forward at 0.25, 1, 10, 60 (existing default), 600 or 3600 times elapsed frame time. A negative sign while paused indicates reverse on resume. Discrete seeks are independent of frame rate |
| Focus and invalidation | Text fields retain arrows and letters. Reject stale scene revisions and actions during view replay. Step and rate are session preferences. They leave detection intervals, tolerances, reports and ephemerides intact |

**Reproduction.** Use the P2h read-only XML, station locations, cubic Hermite policy and empty kernel directory. The first command covers the historical leap second at the end of 2016, signed offsets, coincident instants, large offsets, focus, stale commands, ties, buttons, palette and traces. The second uses the pinned ephemeris and emits `P2J_ROUTE` and `P2J_ISS`. The first four interaction tests failed on fb84a19 before implementation.

```text
cargo test -p stkcraft-ui-egui --lib timeline_transport
cargo test -p stkcraft-ui-egui --lib timeline_iss_checks_every_row_against_access_and_csv -- --ignored --nocapture
```

Check the input SHA-256 and station contexts against the P2h control output and CSV. Sort the original endpoint columns independently of the UI. Separately merge overlaps in order of window start and take the complement over 0–1440 minutes. Compare each key event against the expected time and source. Starting at 0 or 1440 minutes excludes that very instant from the route.

| Scope | Earlier | Later |
|---|---:|---:|
| Three stations separately, six windows each | 36 | 36 |
| Three visible sources together | 36 | 36 |
| Reopened view with GODL hidden | 24 | 24 |
| 19 gaps with no site in view | 37 | 37 |

All 266 visits matched the independently ordered references. These include multiple operations on the same boundaries. At each of the 18 windows, step forward and back by one second. All 36 steps matched at TAI nanosecond resolution. Start at the in point and reverse at 10× with a time increment equivalent to two durations plus 0.25 seconds. Convert the recorded floating-point operands to exact fractions and compute the remainder in seconds. The largest absolute difference for 18 reverse wraps was approximately 3.69×10⁻¹² seconds against a 10⁻⁸ second regression threshold. This checks arithmetic only. Approximate sites, zero EOP, finite sampling and shared ephemeris limitations apply. Frame rate, observed pass accuracy and numerical agreement with STK remain `unverified`.

### P2j additional check for labels at pass boundaries

At the first GODL stop, ISS and GODL labels overlap at the upper edge of the native Chinese dark 3D view. Preserve the original frame and reproduce grouping near both edges and duplicate display names before correcting shared layout and anchor assignment. Keep projected coordinates, picking IDs and time fixed. Repeat native capture with the same ephemeris and window stop and run render tests.

**Result.** `cargo test -p stkcraft-render --lib timeline_label_` first reproduced coincident group baselines and separate anchors receiving the same horizontal position. Both tests pass after clamping the stack as a unit, prioritizing the selection in limited space and assigning labels in visible anchor order while retaining picking coordinates and visibility. Used Shift+Down at the first GODL window. Reviewed the start in English light and stop in Chinese dark. The two native captures at 2026-12-18T13:36:58.320312500Z show the same playhead, highlighted report cell and window end. ISS and GODL appear on separate lines after the fix.

## P2k　Cross-interface replay and read-only access to a saved project

Use the object-pair workflow in [STK Connect Access](https://help.agi.com/stkdevkit/Subsystems/connectCmds/Content/cmd_Access.htm) and the MCP [tools](https://modelcontextprotocol.io/specification/2025-06-18/server/tools) and [version negotiation](https://modelcontextprotocol.io/specification/2025-06-18/basic/lifecycle) specifications. STK numerical agreement remains `unverified`.

1. Reproduce missing project selection and read-only mode. Add failing tests for saved tracks, path-free report previews, error classes and direct attempts to call hidden tools.
2. Share the report calculation, worker path, schemas and error classification across GUI, CLI, control and MCP. Accept a project only at startup. Filter the list and invocation through one policy.
3. Replay the P2h NASA ISS ephemeris and three sites. Compare row order, visibility, event endpoints and CSV. Check file digests after failures. Negative fixtures exercise software contracts only. Verify generated catalogs, regular and external tests, version and changelogs.

### P2k acceptance record

The previous CLI rejected `--project`, lacked `report.preview` and its worker dispatch, and lost engine error classes on ordinary control requests. Reproduced with failing tests first. Preview shares export parameters and computations but has no destination field. MCP filters the explicit catalog by engine effect and rejects direct attempts to invoke excluded tools. See [verified MCP scope](../../mcp.md).

Set `STKCRAFT_ISS_OEM_XML` to the original NASA ISS OEM with SHA-256 `d520a15e974a8cc4b5ede06ff0fb8f51dc50002115e60d8841f75a12c42e5aad`. Two separately runnable tests use the same scene definition. The first reopens a project to compare the named view and the hidden station's access and report. The second drives the GUI and records individual tracks and interval sets.

```sh
cargo test --locked --workspace --test cli mcp_iss_saved_tracks_match_script_and_control -- --ignored
cargo test --locked -p stkcraft-ui-egui timeline_iss_checks_every_row_against_access_and_csv -- --ignored --nocapture
```

Separately applied the GUI's saved `Daily` definition to the P2h project, saved a new file and reopened that file through CLI scripts, local control and read-only MCP. The analysis covers 1440 TAI minutes from 2026-12-18 12:00:00 UTC, with cubic Hermite interpolation, line of sight, a 5 s adaptive step and 0.1 s event tolerance. Row order was YARL, GODL, GRZL with GODL selected and hidden.

- Eight JSON results matched across the three transports. These cover listing and recomputing the view, three single-site access runs and three reports pinned to the respective contexts. MCP text decoded to the same structured content. All three GUI CSV outputs matched byte for byte.
- Six windows per station yielded 18 union intervals, no three-way overlap and 19 gaps including the hidden track in the calculation. Split at distinct endpoints, checked the exact rational midpoint of each of 37 spans for membership and merged adjacent intervals. All endpoints matched the interval sets and GUI CSV. Set digest `cf4189882a23a40e195e1b50bf703f20c2c9564f7b4fb8ab12ddbb8b3fa67e6f`.
- Using another station's real digest returned `stale_analysis` across the three transports. An unknown view or a preview path returned `invalid_params`. The OEM, original and replay projects and existing CSV retained their digests.
- `cargo xtask ci` passed with 1,225 regular tests. The existing 30 optional cases and one new external test passed separately. Approximate ILRS coordinates, zero EOP and finite sampling remain limitations. The midpoint check verifies only the interval algebra. Physical pass-time accuracy and STK numerical agreement remain `unverified`. `cargo xtask parity` returned unavailable.

## P2l　Read-only references, verifiable citations and AI send scope

1. Reproduce failures with isolated directories and loopback sockets. Check direct and staged exports, saves, missing consent, disabled AI, missing keys, question-only requests and replies containing commands. Protocol fixtures exercise software behavior only.
2. Guard the mounted tree from project, report, chart and screenshot outputs, including staging and publication. Preserve physical PDF page order including blank pages, check content identity and reject unsupported page numbers. Keep search, lookup and GUI citations on the same revision.
3. Separate local search, permission to send a question and permission to send excerpts. HTTP defaults to no references. Require specific content digests with explicit redistribution permission for the request. Bound the payload, prevent implicit redirects and treat both sources and replies as data.
4. Use the local [CCSDS checksums](../../../ccsds-standards.sha256) to check the original 502.0-B-3 document and an isolated copy. Cross-check physical page references and retrieved text with a separate PDF reader. No external calls with user documents. Keep original documents, extracts, prompts, replies and keys out of Git and verification records. Check generated knowledge, native and WASM builds, versions and changelogs.

### P2l reference and send scope acceptance

- Read the original 502.0-B-3 PDF from the [CCSDS digest list](../../../ccsds-standards.sha256), SHA-256 `97d1687b4a461ffdf965b9b65923820cc6aa9d1d1c4d4df77a598a53d4a49d81`. The application mounted a byte-identical copy in a separate folder. Independent pypdf 6.21.4 extraction scanned all 221 physical pages of the original for case-insensitive whole words, starting at 1 for the cover.
- First occurrences were Hermite 44, interpolation 19, ephemeris 8, Lagrange 44, quaternion 69 and covariance 10. Search pages, page text and digest-pinned citations agreed. Page 222 was rejected. Both hashes stayed unchanged and no files were added to the copy directory. Set `STKCRAFT_CCSDS_ODM_PDF` to the original and run `cargo test -p stkcraft-standards references_odm_physical_pages -- --ignored` to reproduce the checks.
- Native English light search and retrieval and Chinese dark local mock citation showed physical page 44. Version and licence remained unknown. Remounting invalidates previous results and consent. A separate temporary run checked DEBUG records for six functions. None of the checked question, reply, path or excerpt markers appeared. No document-bearing output is retained in the evidence.
- HTTP tests ran on loopback only. They distinguished a repository README excerpt from another unapproved file and exercised missing consent, disabled service, missing key, remounting, redirects and command-shaped replies. These protocol cases make no scientific accuracy claim. Live answers, external service and STK comparisons remain `unverified`.

`cargo xtask ci` passed 1,235 regular tests. All 32 optional tests passed separately. Knowledge version 57. `cargo xtask parity` reported no STK oracle measurements.

## P2m　Track solo and restore all

The [public STK timeline description](https://help.agi.com/stk/12.10.0/Content/gettingstarted/GetStart_7_TimelineView.htm) covers hiding, restoring and dragging rows. [Video editor track controls](https://helpx.adobe.com/archive/en/premiere-pro/cc/2015/premiere_pro_reference.pdf#page=337) inform temporary isolation. Here solo inspects one access source while retaining original samples, times and intervals. These are interaction references. STK remains unmeasured.

1. Start with native input tests for temporarily inspecting a hidden source without editing each row. Solo follows the selected source and stays outside the saved view. Exit on choosing a derived result, removal, new computation, invalidation or replay. A separate Show all command restores all sources.
2. Share one visibility decision across headers, intervals, snapping, map and globe access overlays and visible-source navigation. Temporarily suppress combined intervals during solo while preserving calculations, references, reports, scenario ruler and numerical curves. Route commands, keyboard and pointer actions through one entry.
3. Replay the pinned NASA ISS OEM and three stations. Solo hidden GODL and compare all boundaries in both directions with the original report. Check exit, switching, reordering, saving and restore all. Check native Chinese dark and English light frames and build gates.

### P2m solo verification

Rechecked on 2026-12-22. Click S in a source header or press S to toggle solo and the prior visibility settings. Solo follows the selection, including another header's S. The eye preserves normal visibility. Clicking it ends solo and toggles that row's normal setting. Show all tracks ends solo and reveals all sources. Recomputing access, selecting a combined result, removing a track or loading a view ends solo. Solo preserves time bounds, profiles, source intervals and saved views.

- Used the pinned P2h NASA ISS OEM with cubic Hermite, three approximate site positions and zero EOP. Epoch 2026-12-18 12:00:00 UTC, span 1440 TAI minutes. Saved a view while temporarily isolating the hidden GODL source, then reloaded and verified it stayed hidden. Set `STKCRAFT_ISS_OEM_XML` to the original and run `cargo test -p stkcraft-ui-egui timeline_iss_checks_every_row_against_access_and_csv -- --ignored --nocapture`.
- An independent script filtered and sorted previously exported full-precision start and stop minutes from the three site CSV files. Keyboard destinations matched site names and TAI minutes in both directions. Solo GODL, hidden GODL and restored all had 12, 24 and 36 steps per direction respectively, 144 matches in total. These checks revisit the same computed intervals under different display settings. They provide no independent physical observations.
- Checked solo and all rows in native Chinese dark and English light windows. Suppressed rows identify the reason. Rechecked English caption clearance against the cursor and range handles. Interaction regressions also exercise source changes, drag ordering, text focus and empty results. Visual checks make no numerical claims.
- `cargo xtask ci` passed 1,237 regular tests and the WASM build. All 32 separately enabled tests passed. STK measurements remain unavailable.

## P2n　Earth orientation for layered analysis

1. Reproduce whitespace column drift on the actual daily file. Read Bulletin A polar motion and UT1 following the [USNO fixed widths](https://maia.usno.navy.mil/ser7/readme.finals2000A). Check calendar date, MJD, consecutive days, both flags, trailing placeholders and resource limits. Pin the external file by SHA-256 and keep it outside the repository.
2. Linearly interpolate polar motion and UT1−TAI over elapsed TAI between consecutive UTC midnights. Recover UT1−UTC at the query epoch. Independently check the table and leap boundary with Astropy. Preserve exact knots. Require explicit permission for predictions. Use [STK scenario EOP](https://help.agi.com/stk/content/stk/sc-earthdata.htm) as a source and coverage management reference. Reject queries outside coverage here.
3. Connect scenario commands, transforms, access, reports, caching and layered replay. Persist only digest and policy and require explicit rebinding on reopen. No implicit downloads, extrapolation or zero fallback. Preserve legacy unset and constant scenarios. Test atomic failure, invalidation and read-only input.
4. Repeat the P2m ISS OEM and three-station run. Distinguish IERS predictions from observational data. Report the scope of numerical, replay and independent checks separately. STK agreement and actual pass accuracy remain unverified.

Step 3 also checks a read-only EOP reference lane between the scenario and movable sources. Map UTC knots to the shared TAI axis. Distinguish I, permitted and blocked P, uncovered time and missing bindings. Share zoom and cursor. Keep the lane outside access combinations, snapping, source ordering and solo. Check compact layout, the prediction transition and both language views.

### P2n validation

Native debug build, 2026-12-22. External files and screenshots stay outside git. Point `STKCRAFT_IERS_A` at astropy-iers-data 0.2026.11.9.0.35.9's `finals2000A.all`, 3,775,228 bytes, SHA-256 `f7c0e9e5033b92ecd2488cf20cdf015c8aa2229f3153eceafd17d862b19fc961`. Predictions may change in subsequent snapshots.

- The former parser failed on the day field. Separate value, uncertainty and flag positions per the [USNO definition](https://maia.usno.navy.mil/ser7/readme.finals2000A) gave 20,031 knots, inclusive from 1973-01-02 to 2027-11-05 at UTC midnight. Excluded 50 trailing date placeholders. Both flags were I through midnight on 2026-10-29. The next interpolation needs P. With automatic downloads off, Astropy 8.0.2 IERS_A.open supplied MJD, PM_x_A, PM_y_A and UT1_UTC_A. The SHA-256 over row-major little-endian binary64 matched the [Rust regression](../../../../crates/frames/tests/finals.rs).
- Independently interpolated using ERFA 2.0.1.5 TAI−UTC and Astropy two-part times. Checked noon, 23:59:59, 23:59:60, 23:59:60.5 and the next midnight for 25 leap days, plus coverage, century and prediction boundaries, 131 instants in total. The maximum absolute differences for polar x and y were 2.78×10⁻¹⁷ and 1.11×10⁻¹⁶ arcsec and for UT1−UTC 8.22×10⁻¹⁵ s. These measure floating-point implementation differences for the same linear model.
- At the midpoint of the [IERS Bulletin C 52](https://datacenter.iers.org/data/16/bulletinc-052.txt) leap, reusing the central EOP for both velocity differences gave 4.10×10⁻⁸ km/s at the approximate GODL site. Separate daily lookups now agree with the leading rotation estimate of 0.361827652 km/s within the regression tolerance of 10⁻⁶ km/s. Constant and zero EOP cannot reproduce real leap changes.
- Reused the P2m NASA ISS OEM, cubic Hermite, approximate three sites and line of sight from 2026-12-18 12:00 UTC for 1440 TAI minutes. Adaptive step 5 s, refinement tolerance 0.1 s. Both days use P and require explicit permission. Six windows per site. A fresh process reopening, rebinding and recomputing the view matched direct per-site computation. All 36 CSV endpoints matched the original minute values. Maximum endpoint changes from zero EOP were about 0.078125 s at YARL and GRZL and zero at GODL. Those changes lie below refinement tolerance and cannot establish a physical improvement.
- Compared 25 common geocentric ISS inertial positions at 60 TAI minute spacing, both endpoints included. Applied ERFA c2t06a (IAU 2006/2000A) with independent EOP samples. Earth-fixed position differences had Euclidean norms from 2.4380 to 3.1826 m. After each implementation subtracted its own zero-EOP baseline, the maximum incremental difference was below 0.000110 m. The full transform retains metre-scale residuals. No attribution to a single model or calibration using those residuals.
- Inspected native Chinese dark at 8× and compact English light at full span for the reference lane, station solo and report labels. Checked rebind, atomic rejection, undo/redo, mixed flags, coverage and discontinuities. Recheck pinned tests with `cargo test -p stkcraft-frames --test finals -- --include-ignored` and `cargo test -p stkcraft-engine -p stkcraft-ui-egui --lib daily_eop -- --include-ignored`. Actual passes, STK agreement and full IAU nutation remain unverified.

## P2o · Shared mission analysis for Rust callers and MCP clients

1. Capture gaps in native process tests. Discover the workflow and generated object cards, reopen a daily EOP project and query `eop.at` without letting the client choose a server file.
2. Move protocol handling into the Rust library `stkcraft-mcp` using a caller-owned engine and streams. Keep startup arguments in the CLI. Reuse the engine's digest and prediction policy checks. Preserve tool permissions, protocol versions and message bounds.
3. Provide a discoverable `stkcraft` workflow Skill. Use one source for the repository and MCP. Generate object data through the engine knowledge pack. Check multitrack results and failures with a separate Rust consumer, stdio and pinned NASA/IERS data.
4. Update both language editions and change records. Run workspace, WASM, layer, knowledge and skill checks. Distinguish native runs from cross-compilation and record unresolved gaps.

### P2o validation

- Five process regressions initially failed on the startup option, resources and tool catalogs. A first attempt to reuse the native automation module failed the WASM check on native-only `render_png`. The resulting standalone L4 crate `stkcraft-mcp` depends on the engine, tracing and JSON. Rendering and UI stay outside its dependency tree. The native control channel is unchanged.
- On Windows, `cargo test --locked -p stkcraft-mcp -p stkcraft-cli mcp_ -- --include-ignored` passed 13 CLI tests and five library tests. Two require `STKCRAFT_ISS_OEM_XML` and `STKCRAFT_IERS_A` as recorded in P2m and P2n. Checks covered object cards against knowledge commands, rejected URIs, blocked file tools, missing pins, mismatches, denied predictions, final lines without a newline, invalid UTF-8, oversized input recovery, output failure, read-only dispatch and DEBUG redaction.
- A separate Cargo project passed four Rust tests using path dependencies. It reused the pinned P2n files and prediction permission, checking the digest of 20,031 daily nodes and 25 leap days. Direct and embedded MCP results agreed on all three tracks. Per-station runs matched 36 previous CSV endpoints. At 25 epochs, daily and explicit scalar inputs to the same Rust transform produced matching Earth-fixed positions. A separate stdio process matched the native engine for EOP, ITRF state, timeline and GODL report. The calculation uses approximate sites and predicted orientation. No new independent astronomy library, observed pass or STK comparison was performed.
- `cargo check --locked -p stkcraft-mcp --target <target>` passed for `wasm32-unknown-unknown`, `x86_64-unknown-linux-gnu`, `armv7-unknown-linux-gnueabihf` and `x86_64-pc-windows-gnu`. These are compile checks. Linux, macOS, FreeBSD and browser execution remain untested.

## P2p · Frame-dependent daily EOP use and velocity provenance

1. Use the pinned P2n Bulletin A snapshot to check 2026-10-29 UTC midnight and the half seconds around it. Reproduce a velocity using P at an I node. Check whether a missing binding incorrectly blocks Earth-fixed sites or celestial-only conversions.
2. Separate celestial transformations, identical terrestrial axes and Earth rotation in frames. Query polar motion and UT1 only when crossing Earth rotation. Keep the one-second central difference. Never substitute zeros for an unloaded table.
3. Apply the same dependency rules to states, orbit reports, access, tracking and timeline replay. Distinguish the analysis interval from the TAI support required for velocities. Check source identity, coverage and prediction permission on the latter and report whether the table contributed. Check independent computations and failures.
4. Compare against original daily fields, fixed site coordinates, NASA ISS OEM and archived windows. Exercise native and read-only MCP paths, update both language editions and the Skill and run workspace gates.

### P2p verification

- `cargo test -p stkcraft-cli --test cli mcp_daily_eop -- --include-ignored` reads raw fields for MJD 61341–61343. TAI−UTC is constant here. Independently weight polar motion and UT1−UTC by integer half-seconds out of 172,800 per day. Compare nine values across three instants with read-only MCP. In a separate optimized build the maximum absolute difference was 5.55 × 10⁻¹⁷ arcsec for polar motion, with identical binary64 UT1−UTC values. This tests interpolation rounding only and cannot estimate physical EOP errors.
- Use the P2n `STKCRAFT_IERS_A` and `STKCRAFT_ISS_OEM_XML` inputs. Before the change an unbound table blocked GODL in Earth-fixed axes, the site's inertial state at 2026-10-29T00:00:00Z missed a prediction and the desktop site-pair preview failed. The Earth-fixed GODL to GRZL line-of-sight calculation now returns a valid empty result even when unbound. Its total duration displays positive zero.
- `cargo test -p stkcraft-engine --lib daily_eop -- --include-ignored` checks I/I at MJD 61342, velocity support ending at that knot and P/P required by the next half-second. Unapproved predictions fail. With approval CSV, TXT and state replies show the checked bounds. ISS states in six celestial frames match the pre-binding results. A site sensor tracking ISS still requires the table. Sensor angles are test conditions with no hardware performance claim.
- Inspected Chinese and English reports on Windows. Four tests in a separate Cargo consumer checked 20,031 knots, 25 positive leap days, 25 Earth-fixed positions and 36 endpoints archived in P2n. Optimized read-only MCP listed 15 tools and 15 resources and served the repository skill verbatim. YARL, GRZL and GODL each returned six ISS windows over 24 hours using predicted polar motion and UT1. Project digest unchanged. All 39 optional workspace tests passed separately. Rechecked the four P2o compilation targets for the MCP library. No additional platform runtime or STK measurement.

## P2q · Ground observer AER rates

1. Compare the public [STK AER Data fields](https://help.agi.com/stk/subsystems/dataproviders/Content/html/dataProviders/AER_Data.htm). Cover azimuth, elevation and range rates for a stationary ground observer under the existing simultaneous geometry model. Establish missing behavior in a caller test first.
2. Register differentiated [ESA Navipedia ENU equations 6–11](https://gssc.esa.int/navipedia/index.php/Transformations_between_ECEF_and_ENU_coordinates) in mathlib. Use simultaneous Earth-fixed relative states. Never difference displayed angles. Keep range rate at the vertical and withhold angular rates there. Test analytic directions, invalid input and traces.
3. Provide a Rust API and `kind=aer, series=rates` with the same access solution, source digest and grid. Preserve default geometry. Connect previews, CSV, TXT, PNG, SVG, MCP, generated knowledge and the skill. Discard stale results on track changes.
4. Check rates, signs, window boundaries and timeline seeks against the P2n sources for three sites, NASA ISS OEM and the pinned daily table. Compare rates to independent position differences, recording samples, discrepancies and limits. Verify Chinese and English desktop views, cross-compilation and workspace gates.

### P2q verification

2026-12-22. Before implementation `report.preview` rejected `series` and the timeline lacked the rates button. A zoomed desktop view exposed stale table scrolling after an exact seek. A regression now covers this case.

Use the P2n pinned `STKCRAFT_ISS_OEM_XML` and `STKCRAFT_IERS_A` files. The 24 hours from 2026-12-18T12:00:00Z use approximate ILRS sites, cubic Hermite interpolation, line of sight, 5 s search steps, 0.1 s event tolerance and explicit EOP prediction permission. Run `cargo test --locked -p stkcraft-cli --test cli mcp_ground_rates -- --ignored --nocapture`. Compare read-only MCP output with central differences of Earth-fixed positions only. Use the signed angle between horizontal projections, the arcsine of up divided by distance, and the 3D norm. Combine derivatives at half-steps 0.125 s and 0.25 s as (4D₁ − D₂)/3. The table gives maximum absolute differences.

| Site | Rows at 60 s including ends | Azimuth rate °/s | Elevation rate °/s | Range rate km/s |
|---|---:|---:|---:|---:|
| YARL | 59 | 4.87755e-8 | 1.27067e-8 | 4.19351e-7 |
| GODL | 69 | 2.66158e-8 | 2.00407e-8 | 3.96151e-7 |
| GRZL | 68 | 1.48272e-8 | 1.02610e-8 | 2.86341e-7 |

- The 196 rows over 18 computed windows match timeline endpoints. These arcs begin approaching and end receding. Other trajectories need not do so. Both methods share the ephemeris and frame model. Observation accuracy, antenna performance and STK agreement remain unverified.
- `cargo test --locked -p stkcraft-engine --test aer` checks old and new fields, context, charts and guarded export. Inspected Windows desktop views at 64× in Chinese dark mode and the full day in English light mode. GUI tests with the same OEM and the earlier zero EOP interaction case check row seeks and releasing the pointer across recomputations. Desktop screenshots and three-site MCP replay use the pinned daily table. Optimized MCP YARL CSV matches direct Rust export byte for byte.
- All 40 optional tests passed separately. Rechecked the four P2o compilation targets for the MCP library. No runtime checks on other platforms.

## P2r · Per-pass topocentric extrema and time averages

1. Compare the per-interval elevation and range minima, maxima and means with the field scope of [STK AERSummary](https://help.agi.com/stk/SubSystems/dataProviders/Content/htmlStyles/Access/Reports/AERSummary.htm). Reproduce the missing interface first. Specify local statistics and search semantics where the public description does not define them.
2. Reuse the Rust topocentric state evaluation. Scan each pass separately, include endpoints and midpoints, bisect rate reversals and integrate using actual duration. Bound work and fail on missing states, unresolved times or exhaustion. Never derive peaks from displayed polylines or rounded values.
3. Connect previews, CSV, TXT, read-only MCP, Skill and bilingual documentation. Make the events seekable from the layered timeline and report. Reuse the access inputs and digest. Reject stale results, invalid modes and supplied windows.
4. Pin the P2n files and check every interval at three sites using independent searches and integration based only on Earth-fixed positions. Compare with the default 60-second grid. Exercise empty, monotone, short and vertical cases, missing data, exact seeks, both desktop languages and cross-target builds.

### P2r verification

2026-12-22. Before the change, `report.preview` rejected `series=summary` and the timeline test found no summary control. The P2n NASA ISS OEM and IERS Bulletin A snapshots were pinned by SHA-256. The 24-hour run starts at 2026-12-18 12:00 UTC, with cubic Hermite interpolation, approximate ILRS coordinates and line of sight. Predictions were enabled for polar motion and UT1. The search step was 5 s, the boundary tolerance 0.1 s and the requested panel cap 60 s.

Set `STKCRAFT_ISS_OEM_XML` and `STKCRAFT_IERS_A` and run `cargo test --locked -p stkcraft-cli --test cli mcp_ground_rates -- --ignored --nocapture`. Project bytes were compared before and after read-only MCP. The reference takes only Earth-fixed positions from the same model, projects onto local up and computes elevation via arcsine and range via the vector norm. Each interval uses a grid at most 1 s apart, 32 ternary search iterations and both endpoints. The reference time means use two-node Gauss–Legendre quadrature over at most 0.5 s per panel. The table gives the largest absolute discrepancies over six windows per site, with 72 event times in total.

| Station | Time s | Elevation extrema ° | Range extrema km | Mean elevation ° | Mean range km |
|---|---:|---:|---:|---:|---:|
| YARL | 0.00142746 | 6.77871e-9 | 3.12034e-8 | 7.57112e-10 | 8.28913e-9 |
| GODL | 0.00111456 | 1.37230e-9 | 2.51262e-8 | 1.06066e-9 | 1.18876e-8 |
| GRZL | 0.000503642 | 2.02726e-9 | 4.53174e-8 | 8.37421e-10 | 1.01479e-8 |

- The initial fixed grid differed from a finer grid by 0.000114418° in mean elevation at GRZL. Adaptive subdivision and independent quadrature retained the 0.00001° regression threshold. The 0.001 s refinement width applies only to detected rate reversals. The two methods differed by up to about 1.43 ms in event time.
- On this run, using only the 60 s grid and exact endpoints underestimated peak elevation by up to 23.99915° (GRZL) and overestimated minimum range by up to 41.19538 km (YARL). These differences are specific to the inputs. On the second YARL pass, peak elevation and minimum range occurred at 242.13505384657117 and 242.13780799056542 TAI minutes respectively. Estimated access boundaries can have slightly negative elevation, retained without clamping.
- The optimized Windows read-only MCP replay checked all three track contexts. YARL CSV matched direct Rust export byte for byte. Inspected Chinese 64× and English full-day views. GUI tests used the same OEM with the existing zero EOP interaction fixture to check all four event lanes, table seeks and pointer release across recomputation. No observed pass, external frame or STK accuracy measurement.
- A separate Cargo consumer called `stkcraft_report::aer::summarize` through path dependencies. All 18 numeric rows and evaluation counts matched the engine. Embedded read-only MCP and optimized external CSV agreed. The linked preview regression checks a mismatched digest and a single changed window boundary. The MCP library passed the four P2o target checks. Runtime tests ran only on Windows.

## P2s implementation plan · Earth orientation at the displayed instant

1. Reproduce sample-only CLI rendering and missing daily prediction flags in scene output. Compare source, load and coverage semantics with [STK scenario EOP](https://help.agi.com/stk/content/stk/sc-earthdata.htm). Keep the library's refusal to extrapolate. Test reopening, unbound files, digest mismatch, coverage and source protection first.
2. Resolve the displayed instant once in the Rust scenario. Share TAI, source, units and separate polar motion and UT1 flags between `eop.at`, 2D, 3D, PNG and control results. Limit annotations to that instant. Reports retain their interval contexts. Use existing commands with explicit local file selection.
3. Check decoded PNGs, read-only MCP and both UI languages against the original P2r ISS OEM, IERS file and saved project. Verify rejection before writing, WASM, layers, regressions, diagnostics and Skill. Separate entry-point agreement from accuracy assessment.

## P2s verification

- Initial regression tests reproduced two failures. The CLI rejected `render --project` and the sample PNG lacked an orientation record. The reader now checks for exactly one `STKCraft.EOP` text chunk. The time-change regression compares decoded pixels to avoid a false positive from metadata alone.
- Used the P2r files after SHA-256 checks. The NASA ISS OEM contains a knot at 2026-12-18 12:04:00 UTC. With no leap second that day, a separate fixed-column reader weighted the P rows at UTC MJD 61392 and 61393 by 716/1440 and 724/1440. PNG values were xp = 0.08901523055555556 arcsec, yp = 0.3446446333333333 arcsec and UT1−UTC = −0.10414867333333333 s. The differences stayed within the floating point roundoff bounds in the test. This checks interpolation and transfer only.
- Compared the map, 2D orbit and 3D render with read-only MCP `eop.at`. An independent Cargo project reopened the project, bound the file, requested `ui.screenshot` through the local control channel and decoded its PNG. Against the optimized 960×600 CLI render, zero of 576000 pixels differed. Both PNGs had SHA-256 `7a6378a952786653f13605b6486436d1677b3a5d2cb8ed0edf1612161d4c3ca6`. This result applies only to the Windows adapter and settings tested.
- A second case kept a node-only OEM object beside an explicitly enabled cubic Hermite object. At 12:02 UTC the node-only state was unavailable. All three scene exports refused and existing files survived. Checked missing data, wrong digest, blocked predictions, coverage and hard links. The timeline test checked the 2026-10-29 midnight knot and half a second later. Inspected the Chinese dark and English light screenshots.
- The optimized build exposed 15 read-only tools and 15 resources. The served workflow Skill matched the repository file. The three stations each produced six windows. The MCP library passed compilation checks for Windows x64, Linux x64, Linux ARMv7 and browser WASM. Native execution was on Windows only. Scene warnings about analytic ephemerides and incomplete orbit previews remain visible. STK agreement, observed passes and predictive accuracy remain `unverified`.

## P2t implementation plan · Near-peak events

1. Reproduce the adaptive miss on 71c2bd7 from YARL to ISS over TAI minutes 140 to 150 with a minimum elevation of 10.69433° and 0.001 s tolerance. This stress threshold truncates the P2r first peak to five decimal places. Compare constraint-aware stepping and time convergence with [STK access options](https://help.agi.com/stk/content/stk/tools-01a.htm). Preserve fixed discovery.
2. Reuse the NASA ISS OEM, approximate ILRS sites, pinned IERS file and cubic Hermite. The independent Rust reference shares only ECEF states. Project the sightline onto the ellipsoid normal, find positive peaks on a 60 s grid over a day, optimize locally and apply the same truncation. Bracket both roots from the peak to a width of 1 microsecond. Test ±5 minutes around each peak with 300, 60, 30, 5 and 1 s steps. Separate missed, extra, split, merged and one-to-one boundary errors. Require no mismatches and at most 1 ms error, recording any violations. This tests discovery against shared states.
3. Use the sourced elevation rate at stationary ground endpoints for explicit elevation, both masks and mounted sensors. Preserve budgets, time scale, missing data and vertical singularities. Version adaptive search and its context digest, refuse stale reports, then check Rust, timeline, reports, read-only MCP, Skill, bilingual records and the full gates.

### P2t additional short-pass acceptance checks

[STK access reports](https://help.agi.com/stk/Content/stk/tools-01.htm) describe at least three AER samples per pass. Check direct and timeline results, rejection of stale digests and sample counts. Add one midpoint to geometry and rate reports only when no interior sample exists. Keep exact endpoints, existing regular grids and the row limit. Fail explicitly if the three instants are indistinguishable. Check merges in separate full-day queries with a common threshold because single-peak probes cannot test merges.

### P2t multilayer identification check

The near-peak screenshot showed three YARL → ISS lanes with indistinguishable endpoint names and counts. Reproduce the ambiguity, then show the precise elevation threshold and a stable track number for repeated pairs on regular lanes. Keep the number in compact mode and full filter details on hover. Preserve header space, theme, ordering, solo, visibility, ruler and project storage.

### P2t verification

The epoch is 2026-12-18 12:00:00 UTC. Use the P2r NASA ISS OEM XML, IERS prediction snapshot and approximate ILRS coordinates. Set `STKCRAFT_ISS_OEM_XML` and `STKCRAFT_IERS_A` to the source files. The [Rust tests](../../../../crates/engine/tests/access_turns.rs) check their digests. Run `cargo test --locked -p stkcraft-engine --test access_turns -- --include-ignored --nocapture`. Each row covers 18 single-peak requests. Maximum absolute differences round up to the next nanosecond. Evaluations are totals per step.

| Step s | v1 misses | v2 matches | v2 worst edge difference ms | Evaluations v1 → v2 |
|---:|---:|---:|---:|---:|
| 300 | 10 | 18 | 0.275190 | 1081 → 1390 |
| 60 | 12 | 18 | 0.453187 | 925 → 1237 |
| 30 | 12 | 18 | 0.453187 | 1064 → 1376 |
| 5 | 8 | 18 | 0.300599 | 2875 → 3133 |
| 1 | 7 | 18 | 0.489677 | 11394 → 11607 |

- Of 90 cases, v1 missed 49. No misses, extras or splits appeared with v2. The first YARL reference window ran from 145.04381834565 to 145.05002993652 TAI minutes, about 0.372695 s. Thresholds deliberately target the peaks, so the rate cannot be generalized. Separately, with a common 2° threshold and 300, 60 and 5 s steps across the full day and three stations, all 54 windows matched without omissions, extras, splits or merges. The maximum boundary difference was below 0.453 ms. Sharing ECEF positions limits the independent check to event finding.
- Vallado et al., AIAA 2006-6753 Rev 3 Appendix D case 00005 covers ground masks at both ends and a mounted sensor. Zero EOP here checks only the algorithm path. The old and new builds returned identical structured fixed-grid results through read-only MCP for the five listed steps and 0.05 s at the first YARL pass.
- One YARL → ISS view used three test thresholds of 10.69433°, 10.6943° and 10.6942°. Checked Chinese dark and English light screenshots, reordering and compact mode. An external Rust client and read-only MCP returned identical geometry CSV on track one. A 60 s sample step gave three geometry rows, three rate rows and one summary. A stale digest returned `stale_analysis`. The project hash did not change. Checked 15 tools, 15 resources and the workflow Skill. MCP compiled for Windows x64, Linux x64, Linux ARMv7 and WASM. Only Windows ran locally. Observed passes, ephemeris and EOP prediction error and comparisons against STK remain `unverified`.

## P2u implementation plan · sensors mounted on OEM spacecraft

1. For P1a/F4 and P1b/F5 check STK [center mounting](https://help.agi.com/stk/content/stk/snLocation.htm) and [targeted pointing](https://help.agi.com/stk/Content/stk/referenceFramesSensorPointing.htm). Share position and velocity at zero offset. Retain the sensor ID, source ID, owner, interpolation, time scale and source digest. Position is independent of pointing. Check the tracking target for access. Keep SPK, extrapolation and undefined directions fail-closed.
2. Reproduce rejection with the same pinned NASA ISS XML, IERS snapshot and YARL coordinates used for P2t. Check nodes, interior states and analysis limits. A spacecraft sensor tracking the same station should reproduce the parent access under the same site mask. Verify that coarse grids cannot bypass missing interpolation or gaps on either the mount or the tracking target. Keep structural counterexamples separate from numerical evidence.
3. Align engine, tracks, access, numerical orbit reports, timeline and scene. Check orbit selection and saved layer replay. Exercise project reload and unavailable sources through Rust and MCP, update the Skill and preserve WASM. Run all quality gates. Displaced mounts, spacecraft attitude, instrument calibration and numerical agreement with STK remain outside this check.

### P2u interface checks

Expose the existing `propagate.track` command in read-only MCP. Add `object.create.sensor` and `sensor.set` to writable sessions. Test schemas, denied writes, in-memory creation and retargeting, rejection of the old access digest and unchanged project bytes. Regenerate object skills from the registry. Independently bisect the Earth ellipsoid normal equation to check the 3D nadir direction of a zero-offset orbital sensor.

### P2u verification

- Reused the NASA ISS XML and IERS snapshot from P2t. Times are TAI minutes from 2026-12-18 12:00 UTC. Selected cubic Hermite explicitly and enabled predictions. Used approximate ILRS coordinates for YARL. The 1° tracking and 60° nadir half-angles are test settings. Actual instruments, observed passes, external absolute positions and numerical agreement with STK remain `unverified`.
- The engine previously rejected OEM mounts and timeline selection returned the satellite. Checked position, velocity, interpolation evidence, owner and IDs at 0, 4, 145.0469207763672 and 1440 minutes in ICRF, ECEF and BodyFixed. All 21 orbit report rows and 151 track points matched the mount's samples. The mount supplies the position source ID. All six full-day tracking windows to YARL matched the satellite's. Samples-only data failed continuous requests even with valid grid nodes.
- From 233 to 251 minutes at a 60 s step and 1 ms edge tolerance the tracking window lasted 659.368286 s and the nadir window lasted 241.372375 s. Using the same ECEF positions, independently solved for the nearest WGS84 point by Lagrange multiplier and bisected the cone edges. Entry and exit differed by 0.139901 and 0.017358 ms. At minute 140 the norm of the difference between the two 3D unit directions fell from 0.0031184 to 4.61 × 10⁻¹⁶. These differences check the algorithms only.
- Inspected Chinese dark and English light views. A separate Rust client and the optimized read-only Windows MCP server agreed on all three tracks after reopening and returned byte-identical 19-row orbit CSV. Checked 16 read-only tools, 15 resources and workflow and sensor skills. Writable retargeting invalidated the old digest without changing project bytes. Without the daily file, Earth-fixed and access requests failed while ICRF still worked. The MCP library passed build checks for Windows x64, Linux x64, Linux ARMv7 and WASM. Runtime checks were on Windows only.

## P2v plan · sensor axes and field of view

1. For P1b, P2 and F4/F5/F6 check STK [orientation](https://help.agi.com/stk/Content/stk/sn-orientation.htm) and [rectangular pattern](https://help.agi.com/stk/Content/stk/sn-01.htm). Retain this library's local north-through-east azimuth and elevation above the horizon. Use the supplied azimuth to define width even at zenith and nadir. Resolve tracking roll from local vertical and expose its singularities. Do not infer vehicle attitude or mounting displacement.
2. Use the pinned P2u NASA ISS, IERS and ILRS data to reproduce loss of azimuth and 3D edge discrepancies for unequal half-angles before changing code. Solve windows independently by ellipsoid projection and four planes. Exercise both endpoints, explicit constraints, azimuth rotation and singularities. Check formulas against analytic boundaries separately from mission evidence.
3. Share axes from frames across access and the 3D scene. Remove silent aperture truncation and identify unsupported projections. Expose instantaneous pointing to Rust, read-only MCP and object skills. Bind the axis convention into access digests. Check project reload, timeline layers, reports, rendered output, failures and platform builds before the full quality gate.

### P2v screenshot follow-up

At minute 242 both screenshots showed a shared highlight fill hiding the identities of all three active tracks. Retain each lane's fill and outline active clips. Show full window duration when the text fits clear of the playhead. Check reordering, compact rows, seeking and color identity while preserving samples, edges and selection.

### P2v verification

- Reused the public P2u inputs, epoch, interpolation and prediction permission. YARL had a 0° mask. The analysis ran from 233 to 251 TAI minutes with 15 s steps and 0.001 s tolerance. A 62° half-width, 38° half-height and −90° elevation were geometry test settings. Azimuths 0° and 90° place the width axis east-west and north-south respectively. Both originally returned [240.544670105, 242.937004089] min. The second window now spans [241.285392761, 243.944877625] min.
- Using the same ECEF positions, independently solved the nearest ellipsoid point with a Lagrange multiplier, tested the four side planes and site horizon and bisected crossings after a 1 s scan. The four edge differences in order were 0.083728, 0.437299, 0.230273 and 0.203976 ms. Reverse endpoints and explicit rectangles agreed. These checks exercise geometry and event solving only. Instrument, attitude, observations, absolute ephemeris and STK agreement remain `unverified`.
- At minute 242 the first 3D vertex originally projected to 61.970601° and 38.197829°. All corrected corners met the 10⁻⁹ degree test tolerance. Also checked a 35° azimuth with 85° × 17° half-angles, a 110° cone and a hidden tracking target. If either rectangular half-angle reaches 90° the view shows a notice and the boresight alone. Inspected three concurrent lanes in Chinese dark and English light views. Reordering and compact mode retained colors and selection.
- Compared the standalone Rust client's output to the optimized read-only Windows MCP server after reopening. All three tracks, both pointing results at the same instant, both access CSVs and their digests agreed. Project hash unchanged. Checked 17 read-only tools, 15 resources and the workflow and sensor skills. An invalid sensor name and an extra frame parameter were rejected.
- Kept the existing visibility contract after regression review. Hiding a mount or tracked target omits related sensor geometry from display and image exports while the solver sees the full scenario. Checked the rim and pointing across hide and restore. A standalone Cargo test using only `stkcraft-engine` and `serde_json` as direct dependencies replayed the results with a lockfile and no GUI. MCP library build checks passed for Windows x64, Linux x64, Linux ARMv7 and WASM. Runtime testing was on Windows only.

## P2w implementation plan · Geocentric nadir and velocity constraints

Continue P1b / F18 and F4–F6. Public semantics from [STK attitude](https://help.agi.com/stk/Content/stk/referenceframesvehicle.htm) · [VVLH](https://help.agi.com/stk/content/gator/eq-coordsys.htm).

1. Start with regression tests. Use pinned NASA ISS OEM, IERS Earth orientation and ILRS YARL station coordinates. Check both velocities by centered position differences and rectangular windows by independent four-plane bisection.
2. Implement explicit nadirEci and nadirEcf in the Rust formula and frame layers for zero-offset Earth satellites only. +Z points to the center, +X follows transverse velocity (height), +Y is +Z cross +X (width). Reject degeneracy. Preserve geodetic, tracking and fixed behavior.
3. Share one model across file I/O, provenance, Access, 3D and the inspector. Use existing Rust, CLI and MCP commands, refresh generated skills and bilingual guidance, test switches, invalidation, layered timeline and reopen.
4. Run standard gates, pinned-data tests and cross-target checks. This tests a modeled attitude. Actual ISS attitude, lever arms, attitude file exchange and STK agreement remain unverified.

### P2w verification

- Same public sources and interpolation as P2u. The NASA ISS OEM XML uses cubic Hermite interpolation. Polar motion and UT1 from IERS Bulletin A are predicted. Use the approximate ILRS YARL site at a 0° mask. Rectangular half-width 62° and half-height 38° are geometry test parameters. The epoch is 2026-12-18 12:00 UTC. Search TAI minutes 233–251 with a 15 s step and 0.001 s tolerance. Digits are retained for replay.
- At minute 242, difference positions 0.1 s to either side in the selected frame and project by dot products. Maximum unit vector residual norms across boresight, width and height are about 2.28×10⁻¹² for inertial and 1.29×10⁻⁸ for Earth-fixed. For windows, independently project velocity from the same states, check four side planes and the site horizon, scan in one-second steps and bisect. Start and stop differ by about 0.130 and 0.370 ms for inertial, 0.014 and 0.317 ms for Earth-fixed. Reverse queries agree. Absolute accuracy, actual payload values and agreement with STK remain `unverified`.

| Layer | Start / min | End / min | Duration / s |
|---|---:|---:|---:|
| ISS → YARL | 236.601188660 | 247.590660095 | 659.368286 |
| NadirECI → YARL | 241.317695618 | 242.986839294 | 100.148621 |
| NadirECF → YARL | 241.303932190 | 242.970237732 | 99.978333 |

- Inspected Chinese dark and English light screenshots and tested 3D corners, access context changes, undo and file reload. FOV-only edits on an existing nadir sensor previously ignored extra target or angle fields. Tests verify rejection without changing the scene or history. Checked frame provenance and both edit outcomes with `--debug-log`. Workspace-wide trace coverage remains incomplete.
- Compared an external Cargo client with the optimized read-only Windows MCP after reopening a project. Three layers, two sets of axes and two access CSVs matched. The project hash stayed unchanged. Checked 17 read-only tools, 15 resources and the workflow and sensor skills. MCP library compilation covered Windows x64, Linux x64, Linux ARMv7 and WASM. Only Windows ran. With the P2u sources configured, run `cargo test --locked -p stkcraft-engine --test access_turns mounted_velocity -- --ignored --nocapture`.

## P2x implementation plan · Range rate constraints and timeline layers

1. Continue P1b, P2 and F5/F7 with [STK basic constraints](https://help.agi.com/stk/Content/stk/constraints-01.htm) and the existing AER rates contract. Reproduce the gap using the P2w ISS, IERS and YARL sources. Use simultaneous ECEF relative position and velocity. Geometric slant range increases at a positive rate in km/s. Interchanging endpoints preserves the sign. Reject coincident geometry.
2. Register the projection in the Rust formula library. Support inclusive lower, upper and two-sided bounds. Reject missing limits, nonfinite values, reversed order and wrong unit fields. Distinguish the two excluded sides in adaptive discovery to catch narrow bands. Preserve fixed mode and document sampling limitations.
3. Share the contract across access, reports, AER, saved timeline layers, CLI, MCP and skills. Distinguish approaching, receding and bounded layers for one pair. Verify lane identity, stale results and boundary explanations.
4. Check signed boundaries by centered differences of position-only distances and independent bisection. Try 60, 15 and 1 second steps at 1 ms refinement. Compare runs within the sum of their refinement tolerances, accounting separately for numerical differentiation. Check Chinese and English screenshots, external Rust replay, MCP stdio, target builds and full gates. No light time, Doppler frequency or STK accuracy claim.

### P2x verification

Use the pinned P2w NASA ISS OEM, IERS daily series and approximate ILRS YARL site. The interval is 233–251 TAI minutes from 2026-12-18 12:00 UTC. Explicitly select cubic Hermite interpolation and allow polar motion and UT1 predictions. All layers require line of sight. Rate bounds are experiment settings. The table records computed values for a 60 s adaptive step, 1 ms refinement tolerance and 5 s AER sampling. Digits support replay comparisons.

| Layer | Range rate km/s | Start TAI min | End TAI min | Duration s | AER samples |
|---|---|---:|---:|---:|---:|
| L1 | ≤ 0 | 236.601188660 | 242.137809753 | 332.197266 | 68 |
| L2 | ≥ 0 | 242.137809753 | 247.590660095 | 327.171021 | 67 |
| L3 | [−2, 2] | 241.826423645 | 242.449165344 | 37.364502 | 9 |
| L4 | [2, 2.001] | 242.449165344 | 242.449333191 | 0.010071 | 3 |

- Form slant distances using only the same ECEF positions. Halving the central difference half-step from 0.1 s to 0.05 s changed four independently bisected crossings by at most 0.018405 ms. Across 18 rate boundary comparisons at 60, 15 and 1 s steps, the largest difference from the 0.1 s reference was 0.456133 ms. The maximum spread across corresponding endpoints was about 0.519 ms, below the combined 2 ms tolerances. All three adaptive runs found L4. A fixed 60 s grid missed it. Finite sampling can still miss reversals.
- Endpoints are estimates. The last L4 sample was about 2.001030 km/s, just above the upper bound, about 0.283 ms from the reference crossing. Tolerance limits time refinement. Rates are never clamped. The independent derivative and boundary check shares the orbit, interpolation and frame transformation. Independent orbit truth and STK comparison remain unavailable.
- Inspected Chinese and English native windows on Windows, including the roughly 10 ms interval. A separate Cargo consumer checked layers, stale digests and four CSVs. After project reload, optimized read-only MCP matched all four Rust tracks and CSVs, listed 17 tools and 15 resources and refused three edits. The project hash stayed unchanged. A writable process test created, computed, previewed and deleted a view in memory.

Configure the P2w files and run `cargo test --locked -p stkcraft-engine -p stkcraft-access -p stkcraft-mathlib -p stkcraft-ui-egui -p stkcraft-cli range_rate -- --include-ignored --nocapture`.

## P2y plan · Scenario analysis period and timeline selection

1. Follow P1b, P2 and F1 with [STK Scenario Basic Time](https://help.agi.com/stk/content/stk/sc-01.htm). First reproduce the missing independent start and stop command on the P2x YARL and ISS case. Separate reference epoch, analysis period and playback selection. Retain epoch-only and duration-only edit semantics.
2. Set UTC, exact TAI or signed TAI minutes from epoch atomically through Rust `scenario.set`. Check conflicts, precision, ordering, overflow, leap seconds and the freeze boundary. Seek to the start on explicit period edits. Verify undo, redo, stale digests and project reload.
3. Show both endpoints in the UI and share one editor between sidebar and menu. Allow timeline marks to prefill the editor with explicit save and stale draft protection. Expose the same command in writable MCP and update the skill and bilingual contract. Verify read-only discovery and dispatch.
4. Use public data and analytic time identities. Reconstruct all four P2x layers from commands alone in an external Rust client and compare archived windows, context hashes and reports. Check MCP replay, target compilation, native screenshots in two languages and quality gates. Distinguish period configuration, ephemeris availability and measured STK agreement.

### P2y verification

- Before the change the ISS test failed on unknown `startMinutes` in `scenario.set`. With commands only, 15:53 to 16:11 UTC relative to 2026-12-18 12:00 UTC yielded TAI minutes 233 to 251, a span of 1080 s. Exact integer seconds were 850924385 and 850925465 relative to the [time contract](../../control-protocol.md) origin. Signed minute limits, exact TAI pairs and UTC start plus 18 minutes reproduced the same four layers. The inputs, choices and bounds were those of P2x. A separate Cargo consumer used only `Engine::execute`. The four-layer JSON file and four CSVs matched the P2x archive byte for byte, covering 147 AER samples.
- Verified the 2016 leap against [IERS C 52](https://datacenter.iers.org/data/html/bulletinc-052.html) and the [IERS offset history](https://hpiers.obspm.fr/iers/bul/bulc/Leap_Second.dat). From 2016-12-31T23:59:60.250000001Z to 2017-01-01T00:00:01.250000001Z the duration is 2 TAI seconds. Checked nanoseconds, undo and redo, rollback, reload, 2027-05-19/20 and later dates. The freeze boundary tests the repository policy and makes no prediction of future UTC policy.
- Clicked Cancel at 850 × 600 logical points without mutating the scene. A competing edit invalidated the draft. Inspected native dark Chinese and light English windows on Windows. L4 marks retained both TAI endpoints. The prior report digest expired and undo restored the recomputed result. Replay exposed stale undo availability in the first `scenario.set` reply. A regression compares it to the immediately following `scenario.info`.
- Optimized writable MCP on Windows exposed 28 tools. Moving the start to minute 243 yielded window counts 0, 1, 0, 0 with L2 starting at minute 243. Reversed bounds preserved the current period on rejection. Restoring the period reproduced all four layers. The read-only session listed 17 tools and 15 resources and refused edits. Both sessions left the project digest unchanged. MCP compilation covered Windows x64, Linux x64, Linux ARMv7 and WASM. Other runtimes and STK agreement remain unverified.

Configure P2x sources and run `cargo test --locked -p stkcraft-engine -p stkcraft-ui-egui -p stkcraft-cli -- --include-ignored analysis_period range_rate_bands mcp_range_rate`.

## P2z plan · Cartesian states over a timeline interval

1. Follow the interval and step semantics of the [STK time-dependent data provider](https://help.agi.com/stkdevkit/Content/DocX/STKObjects~IAgDataPrvTimeVar.html). Reproduce the missing velocity series for the P2y ISS interval with a failing test. Preserve the legacy epoch-based position grid in display units.
2. Expose typed Cartesian samples from one Rust mission snapshot. Share the orbit report time grid. Default to the analysis period and accept a pair of signed timeline offsets in minutes. Use TAI seconds for cadence. Verify each identity, epoch and frame, retaining OEM sample evidence and EOP prediction flags. Including the stop is an STKCraft convention. Reject ambiguous, uncovered, oversized and unsupported requests.
3. Route read-only `propagate.track` through the command schema, MCP, generated object skills and the operator Skill. Update both contracts. Compare pinned NASA OEM nodes, reports, single states and numerical differences of Earth-fixed positions using IERS data and an ILRS site. Verify a separate Rust consumer, MCP, cross-target builds and the full gates. STK agreement remains unmeasured.

### P2z verification

- Before the change the ISS request failed on an unknown `sampleSeconds` field. Using the P2y epoch, OEM digest, explicit cubic Hermite fallback and permitted IERS predictions, minutes 233 through 251 at a 37 s cadence produced 31 samples with a final 7 s step. The six ICRF components matched the orbit preview on the same grid. ECEF samples matched individual `object.state` queries. Only the latter required the daily EOP table.
- Compared 361 original NASA EME2000 nodes over the first TAI day at 240 s spacing, including both ends. The J2000 round trip via ICRF differed by at most 2.7284841053187847e-12 km and 2.6645352591003757e-15 km/s per component. This checks node selection and frame round trips. For the 31 ECEF epochs, a five-point centered derivative using positions at offsets of ±0.25 and ±0.5 s differed from reported velocities by at most 1.931910720287533e-7 km/s per component. The common position model limits this comparison to consistency.
- A separate Cargo consumer sampled YARL and ISS via `MissionSnapshot::cartesian_track` and divided the dot product of relative position and velocity by range. Comparison with the four P2y layers used a 5 s step on the first three and half the short window duration on the fourth to match the AER midpoint rule. Across 68, 67, 9 and 3 epochs respectively the largest absolute range-rate difference was 2.6645352591003757e-15 km/s. The archived CSV files and four-layer results were unchanged.
- Optimized Windows read-only MCP matched the Rust consumer's ICRF, ECEF and four-layer JSON. The Skill matched the bundled text. The project digest was unchanged. Tests covered a leap second, signed bounds, display units, gaps, missing interpolation, limits and trace redaction. MCP compiled for Windows x64, Linux x64, Linux ARMv7 and WASM. Runtime behavior elsewhere and agreement with STK are unverified. Center-mounted sensor tracks kept the sensor ID and the parent's source ID in all nine global frames.

Configure P2y inputs and run `cargo test --locked -p stkcraft-engine -p stkcraft-cli -p stkcraft-mcp -- --include-ignored --nocapture cartesian_track continuous_commands_refuse mcp_skill_metadata mounted_sensor_follows_iss`.

## P2aa plan · Cancellable local analysis tasks

1. Follow section 7 of the project plan and the [MCP 2025-11-25 task specification](https://modelcontextprotocol.io/specification/2025-11-25/basic/utilities/tasks). Reproduce the missing detached `propagate.track` route and lack of MCP background analysis with protocol and interruption tests first.
2. Use Rust analysis snapshots, cancellation checkpoints and publication checks for tracks. Negotiate optional tasks on native MCP using only the read-only analysis catalog. Support submission, nonblocking queries, result waiting, cancellation, expiry and session isolation. Bound concurrency, retention and storage. Keep task IDs and arguments out of diagnostics. Preserve synchronous calls and WASM builds.
3. Verify stable terminal results, refusal of unauthorized and malformed inputs, stale scene rejection, error mapping, disconnects and capacity. Compare ISS tracks, timeline layers, access and reports with P2z inputs over a real stdio process. Exercise an independent Rust client, update the operator Skill and bilingual contracts, and run workspace and cross-target checks. This measures scheduling and result consistency. STK physical accuracy needs a separate comparison.

### P2aa verification

- Before the change, job preparation refused tracks and task negotiation fell back to 2025-06-18. Both legacy and Cartesian grids now observe test cancellation before the third state evaluation. The control server answered a scenario query during computation and refused publication after an interval change. A Rust caller could wait again or cancel after a timed wait expired.
- The reference behavior is [stopping a computation in STK](https://help.agi.com/stk/Content/parallel/usingSTKParallel_Compute.htm). Local execution uses one background slot and an in-memory snapshot. STK cluster execution is outside this implementation and numerical agreement with STK remains unmeasured. Task transport follows MCP 2025-11-25 separately. Calls without negotiation retain synchronous behavior.
- On Windows a separate Cargo consumer created a project with the P2z data and options and started optimized read-only MCP. Eleven completed tasks covered a four-layer timeline, two 31-epoch ICRF and ECEF tracks, four access solves and four per-window rates CSV reports. The trajectory and timeline JSON values and CSV text matched the archives, including 147 AER samples. Repeated retrieval matched and terminal cancellation failed for all eleven. A twelfth request was cancelled before publication and returned no physical result. Project bytes stayed unchanged.
- Tests covered the 32-task limit, expiry, isolation across connections and reinitialization, permit release on disconnect, error classes, unavailable tools and task ID redaction. MCP compiled for Windows x64, Linux x64, Linux ARMv7 and WASM. WASM retains the synchronous route. Linux execution is unverified. Native MCP directly uses the already locked chrono and getrandom 0.3.4 packages. Both declare MIT OR Apache-2.0.

Set the P2z inputs and run `cargo test --locked -p stkcraft-engine -p stkcraft-automation -p stkcraft-mcp -p stkcraft-cli -- --include-ignored native_task bounded_analysis_wait running_solver_observes_cancellation track_control_requests`.

## P2ab implementation plan · Concurrent access to distinct objects

1. Follow the [STK constellation constraint](https://help.agi.com/stk/Content/chains/constellation-02.htm) for at least N objects within a single directed hop. Write regression tests first. Combine all filter tracks per counterpart ID including hidden tracks. Keep only positive-duration TAI spans.
2. Add explicit Rust report and engine queries with separate source and query identities. Preserve any, all and gaps. Connect the layered editor, CSV, timeline.compute, native MCP and generated skills.
3. Exhaust finite interval sets. Compare three-station output with the union of pairwise intersections using pinned NASA ISS OEM, IERS and published ILRS positions. Check duplicate members, ordering, boundaries, rejections and the UI. Rerun workspace, WASM and cross-target checks. Keep accuracy unverified without a measured STK comparison.

### P2ab verification

- Before implementation the pinned ephemeris test failed on unknown `anchorId`. The command now checks membership before solving. The Rust report library derives all four sets in one sort. Exhaustive truth tables cover 4096 three-track combinations over four adjacent cells. Reordering and hiding preserve identities and windows. Mixed directions, invalid thresholds, missing fields, stale solves and modified windows fail.
- Inputs were NASA ISS OEM XML `STKCRAFT_ISS_OEM_XML` (`d520a15e974a8cc4b5ede06ff0fb8f51dc50002115e60d8841f75a12c42e5aad`) and IERS finals2000A.all `STKCRAFT_IERS_A` (`f7c0e9e5033b92ecd2488cf20cdf015c8aa2229f3153eceafd17d862b19fc961`). Explicit cubic Hermite interpolation, predicted pole and UT1 allowed. Epoch 2026-12-18T12:00:00Z, offsets 0 to 1440 TAI minutes, initial step 60 s, refinement tolerance 0.001 s.
- ILRS approximate positions in north latitude, east longitude and height were [GRZL](https://ilrs.gsfc.nasa.gov/network/stations/active/GRZL_general.html) (47.0671°, 15.4933°, 539.4 m), [ZIML](https://ilrs.gsfc.nasa.gov/network/stations/active/ZIML_station_info.html) (46.8772°, 7.4652°, 951.2 m), [MATM](https://ilrs.gsfc.nasa.gov/network/stations/active/MATM_station_info.html) (40.6486°, 16.7046°, 536.9 m). Fixed WGS84 sites with heights converted to km without a datum correction. Three site-to-ISS LOS tracks included hidden ZIML and a fourth MATM track with a 5° elevation threshold.
- For 26 source intervals, independent ellipsoid-normal projection and bisection using the same ECEF positions gave a maximum absolute difference of 0.4341 ms across 52 boundaries. Merging pairwise intersections across distinct stations reproduced all two-site boundaries. Counting tracks would give 3779.752808 s, an excess of 72.274475 s. This checks event and interval logic only.
- A separate Cargo project on Windows reopened the same inputs read-only. Typed Rust, engine commands and native MCP background tasks agreed. For at least one, two and three sites the counts were 7, 7 and 6 with totals of 4748.109741, 3707.478333 and 2855.926208 s. Replayed all three CSV files and the two-site JSON. Project bytes stayed unchanged. Object IDs depend on creation order so hashes can differ between projects.
- Native Chinese and English screenshots covered offsets 905 to 930 minutes. UI tests checked threshold changes, CSV, previous and next boundaries, in and out marks. MCP compiled for Windows x64, Linux x64, Linux ARMv7 and WASM. Runtime tests were on Windows. Thresholds remain session queries. STK accuracy is `unverified`.

With the two inputs above, run `cargo test --locked -p stkcraft-engine -p stkcraft-ui-egui -p stkcraft-cli -p stkcraft-report -- --include-ignored iss_coincidence native_task_stdio intervals:: station_preset interval_inputs timeline_traces_are`.

## P2ac implementation plan · Managed ephemerides across clients

1. Follow section 7 of the global plan on P2 data management. Reference [STK SPICE loading](https://help.agi.com/stk/content/stk/SPICE.htm) for scenario preparation and priority. Require a trusted local root, explicit focus and an external digest catalog. Do not scan arbitrary project attachments. Reproduce partial publication and same-path digest conflicts with real NAIF files first.
2. Move bounded catalog parsing and focus selection to the Rust ephemeris library. Prepare the set outside the engine lock, then publish once in the originating session. Retain manual priority and reject stale work or mismatched content. Limit UI responsibilities to polling, redraw and status.
3. Share loading with the native CLI, read-only MCP and other Rust projects. Expose a path-free set summary and a state precondition. Update the Skill and generated pack. Compare cross-client states with independent JPL testpo.440 components, check concurrent invalidation, rerun external data, CI and cross-target checks. STK accuracy remains unverified.

### P2ac verification

Before this change a missing DE440s file left a time kernel installed. A manually loaded full DE440 at the DE440s path in a temporary directory also passed selection despite its different, verified digest. Both regressions now reject the batch and preserve the original sources. Tests also covered wrong owners, scene replacement, intervening loads, superseded focus, invalid directory replacement and file retries. Switching from Earth to Titan added SAT441 to the DE440s base. Both native language views were inspected with the preceding ISS case and its IERS prediction flag.

A standalone Rust crate called the engine and started release CLI and read-only MCP processes. The three interfaces agreed for ordered set `19e1c3385b6a4357459ec1d9bcc612886b2f0d2eed759b766af25dc04f78ffa9`. The pinned [JPL testpo.440](https://ssd.jpl.nasa.gov/ftp/eph/planets/ascii/de440/testpo.440) comparison used the previously specified range, conversions and thresholds. Maximum absolute differences for Earth relative to the solar system barycenter were 5.960464477539063×10⁻⁸ km across 11 position components and 7.105427357601002×10⁻¹⁵ km per TDB second across 15 velocity components. JPL supplies one reference component per row. The remaining components were checked only for agreement across clients. Detailed and summary MCP results were checked for path removal. MCP compiled for Windows x64, Linux x64, Linux ARMv7 and wasm32.

Place the NAIF files in `kernels/naif`, set `STKCRAFT_DE440_TESTPO` and run `cargo test --locked -p stkcraft-ephem -p stkcraft-engine -p stkcraft-ui-egui -p stkcraft-render -p stkcraft-cli -- --include-ignored --nocapture managed_ kernel_catalog compatibility_catalog`. This measures reading and evaluation consistency only. STK error, full orbit accuracy and all-focus coverage remain unverified. This implementation does not reproduce STK directory scanning or scenario-close unloading. The unified P2 LocalClient is still pending.

## P2ad plan · Local compute client

1. Follow [runtime design sections 5–7](../../runtime-and-data-services.md) and the [STK Engine headless use case](https://help.agi.com/stkEngineOnUNIX/Content/stkEngine/NoGraphics.htm). Reproduce synchronous MCP bypass of an existing analysis permit. Keep lightweight scenario reads available during work.
2. Implement an L3 Rust value contract and local client. Derive capabilities from the command registry. Bind protocol, connection, request order, expected revision and input identities. Test access policy, wrong session, replay, stale work, cancellation and limits. Share analysis preparation and publication checks across desktop, CLI, control and MCP.
3. Compare tracks, access, layered timelines and reports across local tasks, commands and read-only MCP using pinned NASA ISS OEM and IERS inputs. Replay offline from an independent Rust package without a GUI dependency. Run CI, external data and target checks. Remote transport, persistence and numerical STK comparison require separate validation.

### P2ad verification

With a reserved analysis slot, synchronous MCP and direct engine calls previously ran a second track computation. A site control-flow test and a separate process using the ISS project reproduced this. Running and unpublished work now hold the slot. Scenario information remains readable and duplicate computation returns `analysis_busy`. Tests cover protocol version, read-only permissions, foreign handles, stale revisions and source mismatch, replay, cancellation request and acknowledgement, obsolete reports and single publication. Native `info --compute` listed 68 commands, six eligible for background execution. MCP still permits four read-only task tools.

With the pinned NASA/JSC OEM XML, KVN and IERS A files above, run `cargo test --locked -p stkcraft-engine -p stkcraft-cli -- --include-ignored --nocapture local_client_ native_task_stdio info_compute`. A standalone Rust package had no GUI, rendering or MCP dependencies in its normal dependency graph. Separate XML and KVN reads checked 61 TAI epochs and 366 source components from 12:00 to 16:00 UTC on 2026-12-18 at 240 TAI second intervals. Continuous sampling without an interpolation policy was rejected. After explicit cubic Hermite selection every node had `windowSize` 1. J2000 output versus original EME2000 KVN values had maximum absolute differences of 2.7284841053187847×10⁻¹² km and 1.7763568394002505×10⁻¹⁵ km/s. The ICRF output was separately compared with the transformed KVN values. The initial test used these transformed values for J2000. Correcting the comparison axes preserved the original 10⁻⁸ km and 10⁻¹¹ km/s thresholds.

From TAI minutes 233 to 251 in the same ISS project, local tasks, direct calls and read-only MCP agreed on the ECEF track, YARL access, three ground station tracks, concurrent visibility and an AER rates report. This verifies reproduction of the same source product across interfaces. Compute API, engine and MCP compiled for Windows x64, Linux x64, Linux ARMv7 and wasm32. Execution was on Windows x64 only. STK numerical parity is unverified. Remote execution and durable artifacts remain pending.

## P2ae implementation plan · Headless HTTPS computation

1. Follow [runtime sections 6, 7, 9 and 12](../../runtime-and-data-services.md) and the [STK external integration use case](https://help.agi.com/stk/Content/gettingstarted/STKSoftwareDevelopmentKit.htm). Assemble a separate Rust service over the read-only engine and preserve stdio MCP. Exclude file access, edits and scripts from client commands. Run only loopback tests without deployment.
2. Test authorization, limits, revisions, session expiry, lost replies and task retries before implementing mutual TLS, restricted capabilities, handshake, polling, cancellation and bounded terminal retention. Provide an independent Rust library over the shared values. Do not advertise durable jobs.
3. Pin the P2ad ISS project, NASA XML and IERS A. Compare the separate HTTPS process, direct commands and read-only MCP for tracks and coincidence. Check rejection of unauthorized calls and stale inputs, live queries, replay, reconnection and cancellation. Check dependencies, WASM compilation and the full quality gate. WSS, browser execution and persistence require separate evidence.

### P2ae verification

Ran release builds of `stkcraft-server`, the CLI, read-only stdio MCP and an external Cargo project on Windows x64. No renderer or GUI in the server tree. The independent client uses only HTTPS, compute-api and trace from STKCraft. Mutual TLS ran on loopback only. Checked the server, client and MCP on Windows x64, Linux x64 and Linux ARMv7 targets using `cargo check`. Also checked shared values, engine and MCP for wasm32.

1. Fixed the P2ad NASA/JSC XML and IERS A inputs. Project SHA-256 was `7057844b8d54246636c366b1a7d7fdfc220eb86bb8c468e3c832f81ea07222cc`. An initial assertion compared the snapshot digest with the file hash. After checking `Engine::scene_revision`, verified the file digest `f7c0e9e5033b92ecd2488cf20cdf015c8aa2229f3153eceafd17d862b19fc961` separately from `93296b3d539037b0306dd0087d0d9ad722d1c06a364f9a9bec7dd286b80c5deb`, which includes the model, prediction policy and loaded flag. Both polar motion and UT1 used predictions.
2. `cargo test --release --locked -p stkcraft-server -- --include-ignored` used `STKCRAFT_ISS_PROJECT`, `STKCRAFT_IERS_A` and a disposable `STKCRAFT_TEST_TLS_DIR` with ca.pem and server, client and other PEM leaves and .key files. The CA signed both client leaves and only client was authorized. Anonymous, other, wrong-root and mismatched-key attempts failed. Dropped the connection after submitting without reading the response. Reconnected, found the original job, queried objects, rejected competing analysis, retried identical bytes, rejected changed content and reread the terminal result. Also checked cancellation, replacement, restart invalidation and unchanged project bytes.
3. External Rust replay starting 2026-12-18 12:00 UTC over 1440 TAI minutes covered ECEF samples every 240 seconds, YARL line of sight to ISS, three station layers with two-station coincidence and per-pass AER summaries. All four results matched by field across HTTPS, CLI and MCP. The first rebuilt project used default 60 and 1 second search settings and failed the archive comparison. After restoring the original 5 second step and 0.1 second tolerance, the 19187-byte timeline matched P2ad SHA-256 `0c851a21010457c92f07be6aa830c6898bcbef8157448ab4469b7cfbfee5b820`. Cubic Hermite and the original site coordinates were retained. This verifies interface reproduction. STK accuracy remains unverified.

4. The independent Cargo replay and HTTPS integration test also evaluate horizon signs using [NGA WGS 84 parameters](https://earth-info.nga.mil/?action=wgs84&dir=wgs84) and the three P2ad station coordinates and heights. With geodetic normal `n` and semiaxes `a,b`, compare `n·r` with `‖diag(a,a,b)n‖ + h` in km. All 1083 station comparisons at 361 Earth-fixed samples with zero-degree masks matched window membership. For each of 36 boundaries across 18 windows, `object.state` supplied both bracket endpoints. All 72 signs matched the expected crossing direction. This test reuses the engine’s ECEF states and cannot independently validate the orbit, Earth orientation, site accuracy or event completeness.

## P2af implementation plan · Same-origin browser computation and layered timeline

1. Follow [project plan section 7](../../project-plan.md), [runtime sections 6 and 12](../../runtime-and-data-services.md) and the [STK external integration workflow](https://help.agi.com/stk/Content/gettingstarted/STKSoftwareDevelopmentKit.htm). Start with browser POST Origin, authority, size and asset path tests. Keep native defaults, mutual TLS and authorization of a single client leaf. Enable same-origin assets only by explicit host selection.
2. Build an independent asynchronous Rust/WASM client against the native protocol and server CommandSpec. Check requests, revisions, sources and terminal states. Select a saved timeline and explicitly start work. Support cancellation, reconnect, layered windows, seeking and zoom. Keep scientific computation on the host and use generated WASM bindings. Application code in the browser never handles private keys.
3. Reuse P2ae XML, IERS A and ISS project inputs. Compare a real browser and an independent Rust caller against one server and verify session, inputs and results. Check origin denial, cancellation, stale data, track visibility and viewport changes. Record rendering and regression evidence. Event push, durable recovery and numerical STK comparison require independent acceptance.

### P2af verification

On 2026-12-22 Chrome and a separate Cargo project used the same read-only service on Windows x64 loopback with host-managed client certificates. Follow the [runtime guide](../../runtime-and-data-services.md#same-origin-layered-timeline) and reuse the P2ae inputs.

| Input | SHA-256 |
| --- | --- |
| ISS .stkcraft | `7057844b8d54246636c366b1a7d7fdfc220eb86bb8c468e3c832f81ea07222cc` |
| ISS OEM XML | `d520a15e974a8cc4b5ede06ff0fb8f51dc50002115e60d8841f75a12c42e5aad` |
| IERS A | `f7c0e9e5033b92ecd2488cf20cdf015c8aa2229f3153eceafd17d862b19fc961` |

- The run covered 1,440 TAI minutes from 2026-12-18 12:00 UTC with a 5 s step, 0.1 s tolerance, cubic Hermite interpolation and predicted polar motion and UT1. The saved `ISS · ILRS` view used anchor 1 and a minimum of two distinct counterparts. YARL, GRZL and GODL had six windows each, with 171.05 minutes displayed for the union and zero qualifying intervals. The ordinary view without the threshold also completed.
- The browser download, native retrieval of its terminal response, a new native submission and the P2ae archive agreed byte for byte. Compact JSON size was 19,187 bytes, SHA-256 `0c851a21010457c92f07be6aa830c6898bcbef8157448ab4469b7cfbfee5b820`. Set `STKCRAFT_ISS_TIMELINE` to that archive and run `cargo test -p stkcraft-web -- --ignored` to check the original and reject corrupted copies. Agreement cannot certify the shared solver's absolute accuracy.
- On the debug server cancellation published no result. Disconnecting during polling and reconnecting from the same page retrieved the original task. After another disconnect the native client collected the terminal result and started a replacement. The old page rejected it. Protocol tests reject foreign origins, ports, paths and malformed responses.
- Inspected 1520 × 930 and 390 × 844 viewports, light and dark modes, selection, ordering, hide, solo, compact layout, playback, jumps, scrubbing and zoom. Viewport emulation does not establish device support. All 75 optional tests passed. Linux x86-64 and ARMv7 checks were cross-compilation only. Public networks, durable recovery, offline Workers and numerical STK comparison remain unverified.

## P2ag implementation plan · Task events and recovery

1. Use [runtime sections 6, 7 and 9](../../runtime-and-data-services.md), the [STK event interface](https://help.agi.com/stkdevkit/12.5.0/Content/DocX/STKObjects~IAgStkObjectRootEvents.html) and [RFC 6455](https://www.rfc-editor.org/rfc/rfc6455.html) to design read-only WSS notifications. Test origins, certificates, task identity, ordering, gaps, replacement, cancellation and limits. Send observed progress only. Retrieve authoritative results over HTTPS.
2. Add bounded history, resynchronization and subscription limits to the Rust protocol and service. Support cursor-based resume for native Rust and browser clients with a bounded browser polling fallback. Preserve MCP's own task protocol. Update the Skill, knowledge pack and bilingual runtime guide.
3. Use the pinned P2ae ISS project, OEM XML and IERS A to exercise observation, disconnect, resume and cancellation. Compare the full output to the archive and verify that browser and Rust clients observe the same task. Transport checks cannot certify STK numerical accuracy.

### P2ag verification

- On 2026-12-22 Chrome on Windows x64 used a release Rust/WASM build and a local debug service with mutual TLS. See P2af above for input hashes. The ISS orbit, three stations, time span, predicted IERS A data, step, tolerance, anchor 1 and minimum of two distinct counterparts were unchanged.
- Browser request 4 reached sequence 35 and fetched the HTTPS task resource just once. A separate Cargo project replayed all 35 notifications, then submitted request 5, disconnected after sequence 1 and resumed from there. It saw 34 notifications in total. Both terminal states recorded 106,568 state calls. Sampling affects the notification count, which cannot measure percentage complete.
- The browser download and native retrieval of request 4 and the native retrieval of request 5 matched the P2ae archive byte for byte. Each was 19,187 bytes with SHA-256 `0c851a21010457c92f07be6aa830c6898bcbef8157448ab4469b7cfbfee5b820`. The 18 union intervals totalled 10,262.8125 seconds with zero qualifying coincidences. This checks transport and repeatability. Absolute accuracy remains unverified.
- One browser run cancelled near sequence 12 and published no result. Another went offline near sequence 12 and recovered the original task on the same page at sequence 32 with an identical digest. An older P2af service without the event capability header used polling directly with the same digest. Tests also covered stale cursors, replacement tasks, invalid ordering and history overflow.
- All 75 optional tests passed along with WASM Clippy and Linux x86-64 and ARMv7 cross-compilation checks. No runtime tests on other operating systems or browsers, public network tests, cross-restart recovery or STK measurements.

## P2ah plan · Earth-fixed orientation and independent three-site check

1. Address F2 and N3 using the [STK Earth fixed provider](https://help.agi.com/stk/12.9.0/Subsystems/dataProviders/Content/html/dataProviders/Earth_Fixed_Frame.htm) for the ICRF pole, angle from the ascending node, matrix and orientation differences. Write failing tests first. Preserve existing mission calculations and archives.
2. Implement a separate X, Y, s rotation in Rust frames using [IERS Conventions 2010 chapter 5](https://iers-conventions.obspm.fr/content/chapter5/icc5.pdf). Accept only explicitly supplied, pinned numerical tables 5.2a, 5.2b and 5.2d. Check published values, missing or corrupt tables, limits and leap seconds. Synchronize the command, MCP, Skill, knowledge and bilingual notes.
3. Using the same OEM, IERS A and sites as P2ae, recompute Hermite interpolation from EME2000 nodes, Earth orientation and local horizon roots separately. Compare 361 Earth-fixed positions and every edge with two scan spacings. Report maxima, sampling limits and prediction flags. Limit conclusions to these inputs.

4. Cross-target follow-up. WASM Clippy identified native assumptions in staging-file closure and analysis dispatch. Preserve close-before-rename, previous projects on failure and synchronous WASM execution. Check failed saves and analysis requests, then repeat cross-target checks.

### P2ah verification

Verified on Windows x64 on 2026-12-22. External inputs were read-only. See P2af and the [three IERS table digests](../../mcp.md#inspecting-earth-fixed-attitude) for input identities. All numerical comparisons used the archived inputs and published example below. Corrupt files, invalid numbers and missing tables exercised rejection only.

1. For 2007-04-05 12:00 UTC in [IAU SOFA Earth Attitude section 5.6](https://www.iausofa.org/s/sofa_pn_c.pdf#page=32), the Rust API used explicit dX = +0.1750 mas and dY = −0.2259 mas. Across the nine published matrix components the maximum absolute difference was 5.978×10⁻¹³. Only this example used those pole corrections. The command comparisons below use the nominal pole.
2. Used the first 361 EME2000 nodes of the NASA/JSC ISS OEM XML starting at 2026-12-18 12:00 UTC with 240 TAI seconds between nodes. The check shares CCSDS decoding, TAI, fixed frame bias and site coordinates. It separately evaluates cubic Hermite, linearly interpolates the three original IERS A rows for MJD 61392 through 61394, applies the CIO rotation and intersects the local WGS 84 tangent planes. Both polar motion and UT1 carry prediction flags. Distances from mission Earth-fixed positions ranged from 2.395586 to 3.182610 m. The largest orientation difference was 4.679209×10⁻⁷ rad.
3. Scanned the entire day twice at 17 s and 3 s, bisecting each sign change 27 times. YARL, GRZL and GODL each had six above-horizon windows, giving 36 edges. Maximum absolute edge difference between scans was 5.9605×10⁻⁸ s. Against the 3 s scan, mission sampling at 5 s with tolerances of 0.1 s and 0.001 s gave maximum absolute differences of 0.037264 s and 0.00087737 s respectively. Sign-change searches can miss brief events between samples. Model, interpolation and solver differences contribute. Absolute accuracy and STK numerical agreement remain unverified.
4. Read-only MCP returned the same result at the start via UTC and elapsed time. An external Cargo project recomputed both matrices and the relative angle and compared the complete HTTPS and MCP attitude results over local mutual TLS. With the tables bound, the layered timeline still matched all 19,187 bytes of the P2ae archive. See P2ag for its digest.

5. All 77 optional tests passed. After the cross-target adjustments we reran the three-site check, six local client tests and one mutual TLS test in release builds. Save regressions covered failed replacement, staging collisions and diagnostic privacy. WASM production libraries and the `access_turns` target passed Clippy. Linux x86-64 and ARMv7 passed cross-compilation checks. No browser or other operating system was exercised in this iteration.

Set `STKCRAFT_CIO_DIR`, `STKCRAFT_ISS_OEM_XML` and `STKCRAFT_IERS_A` to reproduce. The first command prints the matrix difference. The second prints all nodes, edges and summary values.

```text
cargo test --locked -p stkcraft-frames --test cio -- --include-ignored --nocapture
cargo test --release --locked -p stkcraft-engine --test access_turns iss_cio_day_against_mission -- --ignored --nocapture
```

## P2ai plan · Project-selected Earth rotation

1. Extend P2ah and the P2 compute contract. Use [STK scenario EOP](https://help.agi.com/stk/content/stk/sc-earthdata.htm) and [central body frames](https://help.agi.com/stk/Content/stk/referenceFramesCentralBodies.htm) to define the scenario inputs. Start with failing tests on archived data. Preserve strict coverage checks and refuse extrapolation.
2. In Rust frames and scenario, enable the IERS 2010 CIO model explicitly with verified daily EOP and three coefficient tables. Share the selection across positions, velocities, sites, sensors, camera axes and Earth attitude. Preserve the existing celestial conventions including TEME and the differencing step. Keep display interpolation out of analysis.
3. Integrate eop.load, persistence, rebinding, undo, snapshot identity, tracks, layered timelines and reports. Bind external data through the host. Read-only callers cannot supply paths. Preserve legacy results. Synchronize command, knowledge, MCP and Skill.
4. Use the P2ah inputs and reference. Check 361 positions, velocity derivatives and every rise and set at three sites, comparing the models. Recheck missing tables, conflicting policies, undo and transport agreement. Record cross-target build and execution limits.

### Additional acceptance plan for layout and objects

1. Capture English and Chinese baselines with the same ISS project. Separate time, layers and actions following the [STK timeline](https://help.agi.com/stk/12.9.0/Content/gettingstarted/GetStart_7_TimelineView.htm). Use an eight-point grid and four-point inner gaps. Stabilize menus, tools, side panels and clocks. Check label collisions without moving scientific positions. Exercise wide and narrow windows, both themes, pointer and keyboard input.
2. Review all twelve catalog entries against the [STK object model](https://help.agi.com/stkdevkit/Content/stkObjects/ObjModProgramming.htm). Audit parameters, constraints, operations, units and parentage against actual engine support. Correct unsupported fields and operations. Project read-only discovery, MCP and generated skills from the same definitions. Test unavailable types.
3. Replay the original OEM, EOP and coefficient snapshots across entry points. State limitations by type. UI tests, model differences and internal consistency cannot certify agreement with STK.

### P2ai verification

- Reused the P2ah NASA/JSC ISS OEM XML, IERS Bulletin A, three series files and YARL, GRZL and GODL sites. Both polar motion and UT1 are predictions. CIO is opt-in. Earlier projects retain P03. A change of model alone requires replacement consent. Reopening needs host bindings. Tests cover undo, invalidation, conflicts, missing data and protection of original files. See [MCP](../../mcp.md).
- The velocity check first exceeded the existing 10⁻⁵ m/s difference limit. The ERA calculation from [IERS chapter 5](https://iers-conventions.obspm.fr/content/chapter5/icc5.pdf) now separates whole UT1 days and fractions. At the [SOFA §5.6](https://www.iausofa.org/s/sofa_pn_c.pdf#page=32) epoch the 100 ns increment residual with fixed UT1−UTC was 1.7171×10⁻¹⁵ rad. Including the example pole offsets gave a maximum matrix component difference below 5.8565×10⁻¹⁵. The operational CIO model has no observed dX or dY.
- Starting at 2026-12-18 12:00 UTC, 361 fixed-frame positions over 24 hours showed zero difference with shared code. At 359 interior nodes we averaged left and right five-point derivatives sampled one second apart, including the midnight EOP knot. The largest velocity residual was below 1.502×10⁻⁷ m/s. The endpoints lack bilateral support. The two rotation models gave position differences between 2.395595 and 3.182594 m.
- Separate 17 s and 3 s horizon scans used 27 bisections per sign change. Each station had six windows. All 36 reference transitions from the 3 s scan were inside the CIO brackets with 5 s sampling and 0.001 s tolerance. Maximum absolute midpoint discrepancies were 0.000301611 s for CIO and below 0.000877370 s for P03. The reference shares decoding, TAI, axis bias, CIO rotation and site inputs. It separately evaluates Hermite interpolation, daily interpolation, the local horizon and root solving. Sign changes can miss short events. These comparisons do not measure absolute accuracy.
- A separate Rust consumer checked nodes, intervals, CSV and both matrices. Over mutual TLS on loopback, HTTPS attitude and the asynchronous timeline matched the full read-only MCP JSON. PNG STKCraft.EOP text matched the CLI output byte for byte. The P03 archive matched P2ae. Two release runs produced identical 397 node and edge records.
- Checked methods and registered inputs for all [twelve skills](../../knowledge-and-skills.md). Four editable instances, one scenario container and one access computation expose methods. The six other entries expose none. Ran the Windows GPU workspace, keyboard and pointer tests. Reviewed English and Chinese light and dark layouts at 960, 1024, 1472 and 1600 points. Six neighboring labels had disjoint bounding boxes. Orbit preview limitations remain visible. The displays use the same ISS project.
- 80 optional tests and the release day replay passed. WASM production and test targets passed static checks. The core and services passed Linux x86-64 and ARMv7 cross-checks. No execution on other operating systems or in browsers. STK black-box accuracy and relative performance remain `unverified`.

## P2aj implementation plan · SVG controls and layered workspace

1. Check PNG loading, always-visible action labels and character buttons in the browser. Apply Electric Orbit from [spacelibre VI](https://github.com/spacelibres/vi). Keep names, units, axes, warnings and confirmation choices legible.
2. Render bounded SVG at the target density in Rust. Share artwork across native and WASM. Cover navigation, tracks, transport, forms, reports and data tools with consistent tooltips, shortcuts, selection and disabled states. Accept only verified original brand marks.
3. Replay the original ISS mission. Check pointer targets, hover, keyboard, both themes and narrow screens. Review Chinese and English renders. Compare identical mission exports before and after the changes. Continue with fixed LLA and heading afterwards.

### P2aj verification

- Windows release-mode library runs passed 225 desktop and 2 browser tests including external inputs. Each control drawing rasterized at 16, 18, 24, 32 and 48 pixels. Checked mixed sizes, tint changes, pointer and keyboard hints, accessible names, disabled actions, unsafe markup and oversized images. GUI unit tests now isolate recent projects from desktop settings.
- Inspected GPU renders of the ISS project at 960, 1024 and 1600 logical pixels in English and Chinese. Inspected the archived browser board in headless Chrome at 800 and 1440 pixels. The browser test checked 22 SVG buttons on that report. This is a static render. Live browser input over mutual TLS remains unverified.
- Replayed 24 hours of ISS visibility at YARL, GRZL and GODL over read-only MCP. Six intervals per station. The compact JSON for each model matched its own archive byte for byte. SHA-256 for P03 was `0c851a21010457c92f07be6aa830c6898bcbef8157448ab4469b7cfbfee5b820` and for IERS CIO was `866c5aa9381993b0b8bc6c1e717f9240a14e68043a804e6e0f05271d27e19ce7`. The inputs include predicted Earth orientation. The check establishes repeatability for these inputs only. STK accuracy remains `unverified`.

## P2ak implementation plan · Earth-fixed LLA and velocity heading

1. Follow the public STK 13.1 [LLA State](https://help.agi.com/stk/subsystems/dataproviders/Content/html/dataProviders/LLA_State~Vehicle.htm) and [Heading](https://help.agi.com/stk/13.1.0/SubSystems/dataProviders/Content/html/dataProviders/Heading.htm) field definitions. Check pole height and distinguish vehicle horizontal speed from speed along the ellipsoid.
2. Fix the inverse WGS84 transformation first. Register the rate and heading formula. Share ITRF states, exact TAI instants, OEM interpolation and daily orientation evidence across Rust, commands, read-only MCP, the report panel and exports. Reject missing inputs and leave undefined angles empty.
3. Replay the ISS OEM and station project. Compare against independent geodetic inversion and time derivatives, then compare data through the actual interfaces. Exercise invalid inputs and singular geometry separately. Mark unmeasured STK parity unverified.
4. Check centric coordinates of the **normal foot** against the independent ellipsoid solution for every sample. Compare projected and Earth-fixed rates separately. Review both panel sizes, retain EOP quality, test sample picking, and reject mismatched replay evidence.

### P2ak results

- Replayed the P2ai project `0da1733f7e0e68f509c9a25e2baf3c6ff2c59aa9f94654cbf3716f7b1c135b34` with the same NASA ISS OEM, Bulletin A predictions, CIO series and user-selected cubic Hermite policy. The 24 h grid starts at 2026-12-18 12:00 UTC and includes 361 instants 240 s apart, crossing the antimeridian 14 times. The station checks use approximate ILRS coordinates without a height datum correction.
- Independently solved the ellipsoid normal foot by bisection. Maximum absolute differences were 2.78e-15 rad for geodetic coordinates, 2.62e-12 km for height, 4.45e-16 rad for centric coordinates of the foot, 3.64e-12 km for radius and 1.99e-15 rad for velocity direction, rounded up. At 359 interior epochs the mean of forward and backward five-point derivatives with 1 s spacing differed by at most 6.59e-14 rad/s, 9.88e-12 km/s in height rate and 1.01e-10 km/s in subpoint speed. These checks share the state and rotation implementation. They do not establish measurement accuracy or STK parity.
- A standalone Rust consumer compared all sample fields between single instants, a track and MCP. All 17 CLI columns agreed. Read-only MCP and CLI CSV bytes had SHA-256 `1b93b73a0907abece75903d02381796c4335443d7c72a1781e1f40f90dcfb927`. P03 rejected the CIO digest before writing. Checked five SVG modes and sample picks, 326×360 pt report bounds and light/dark workspace renders. The EOP and verification labels stay visible.
- Fixed the missing MCP entry for `object.subpoint`. Read-only discovery exposes the boolean parameter and all 17 sample fields at TAI minute 720 match the corresponding preview row.

## P2al implementation plan · mathlib4 evidence for scientific algorithms

1. Inventory every registered formula and separately track algorithms outside that registry. Keep model assumptions, exact theorems, numerical implementation, empirical inputs and validation evidence distinct. Do not promote a formula because an auxiliary identity compiled.
2. Build the pinned Lean 4 and mathlib4 project. Add scoped theorems for the current formula families, audit declarations and axiom dependencies, and block unsupported proof claims. Formal artifacts remain separate from native and WASM binaries.
3. Expose evidence, source identities, limitations and remaining obligations through Rust, generated knowledge and read-only MCP. Require a reproducible verification run and an explicit strict gate before calling the whole library verified. Do not change shared CI.
4. Prioritize counterexamples discovered during formalization. Check domain boundaries, the connection to executable arithmetic, numerical error and independent evidence before extending verification claims.

### P2al verification record

- Recompiled the project modules with Lean 4.7.0, pinned mathlib4 and existing compiled dependencies. Audited axioms for 27 scoped theorems. Rust syntax checks locate the registered functions and track 12 additional public kernels separately. The strict check refused whole-library verification. Zero Rust algorithms have full refinement proofs.
- Read-only MCP returned the expected evidence for all 27 IDs and none for an unknown ID. The knowledge pack and Skill distinguish model sources, propositions, hypotheses, implementations and numerical evidence. Check evidence before recommending an algorithm. Missing evidence or failed preconditions preclude verified-only use.
- The WGS-72 J3 equatorial regression failed before the fix. An independent Cargo consumer and the engine test compared the potential gradient on 361 ITRF positions from a NASA ISS OEM. Legendre recurrence and five-point differences with steps of 0.5 and 1 km gave a maximum component difference of 4.913170564835312e-14 km/s² against analytic acceleration. The ephemeris provides positions only. IERS A includes predictions. This comparison establishes neither physical fidelity nor STK parity.

## P2am implementation plan · Executable correspondence

1. Begin with elliptic Kepler root existence, uniqueness and the relationship of residual to forward error. Inspect Newton branches, stopping rules, ill-conditioned regions and failures. Real-arithmetic results alone leave algorithm status unproved.
2. Distinguish reference formulas, propagation call paths and external inputs. Map time, frames, interpolation, perturbations and access events by call site and classify the remaining 12 public mathlib functions. Record missing evidence and avoid percentages until the denominator is known.
3. Require machine-checkable implementation and rounding evidence before enabling strict use for individual paths. Continue auditing sources, permissions, observational uncertainty and independent comparisons separately.

### P2am verification record

- Pinned Lean and mathlib4 rechecked 30 scoped statements and their axioms. The real Kepler inverse has existence, uniqueness and a forward bound conditional on a residual error budget. The bounded Rust solve fixes analytic near-parabolic and small negative phase regressions. Binary rounding budgets remain open. Zero complete algorithms are proved.
- Read-only MCP reopened separate TwoBody, J2, J4, HPOP and SGP4 scenarios using Vallado case 00005. Verified the scope for the first three, initialization only for HPOP and no such reference for SGP4. Verified proof digests and regression criteria for all 30 exact IDs and the unknown-ID path.
- For 361 ICRF states from the NASA ISS OEM, independently recovering elements and reconstructing the epoch gave a maximum position difference of 2.6644469608600507e−11 km. At ±60 s the maximum difference against independent Cartesian RK4 was 4.31411216618705e−11 km. A separate Rust consumer compared 1,441 TwoBody results using published case 00005 mean elements against bisection and true-anomaly geometry. The maximum difference was 6.255049398186893e−11 km. These checks measure numerical consistency within one model. Real prediction accuracy and differences from STK remain unmeasured.
- Eleven other public functions remain open. Five cover inverse geodesy, precession, obliquity, frame bias and equinoxes. Two cover window selection and cubic Hermite. Four cover inverse time and calendar conversion. Review SPK window selection separately from the OEM path with exact TAI differences. Shared formulas provide no proof of the calling algorithms.

## P2an implementation plan · Checkable Kepler numerical error

1. Enclose the real residual for a candidate on the signed principal branch with reproducible intervals. Start with finite inputs on an explicit branch. Separate truncation, rounding, angle reduction and input errors. Mark insufficient evidence unverified.
2. In mathlib4 verify how the enclosure implies the forward bound. Recheck published inputs and analytic limits from an independent Rust consumer. Test rejection of tampering, domain mismatches and inadequate precision.
3. Distinguish evidence for one output, proof of an entire algorithm and physical applicability in Rust, knowledge, MCP and object skills. Extend coverage by call path to time, frames, interpolation and events. Keep the strict check closed for outstanding obligations.

### P2an verification record

- `Stkcraft.kepler_00005` checks the two-body equation for published case 00005 at its epoch with exact rationals. Eleven triple-angle steps enclose the sine for the actual Rust bit patterns. The proved residual bound yields absolute eccentric anomaly error ≤ 10⁻¹⁵ rad. Lean rejected the initial narrow final enclosure. A wider intermediate enclosure passed with the same final threshold, including project recompilation and axiom checks.
- An independent Rust consumer parsed the published TLE again. Flipping the lowest bit of any one value or requiring 10⁻¹⁶ rad rejected the match. Read-only MCP field checks covered 30 IDs. Only `orbit.twobody.kepler` carried the individual certificate. It covers none of the other 1,440 epochs, ISS initial conditions or other propagators.
- This theorem checks one final output against exact inputs without assumptions on intermediate floating-point computations. Proof of the general solver, printed angle conversion and the orbit model remains open. One certified output and zero complete algorithm proofs.

## P2ao implementation plan · Reusable error evidence

1. Generate proposed intervals with bounded Rust tooling and check exact claims in Lean. Prioritize the principal domain, symmetry and natural boundaries. Keep argument reduction as a separate open obligation and retain the algorithm status.
2. Inspect conditioning, interval growth and stopping criteria at small angles and near the parabolic limit. Record input classes where the bound is insufficient. Use independent methods and held-out epochs from the same published source. Test pass rates convey no accuracy estimate.
3. Audit interpolation windows and time conversions that lack separate entries. Identify actual callers and time scales before adding theorems. Distinguish declarations, executable dispatch and physical validity before extending object capabilities.

### P2ao acceptance record

- The TwoBody calculation for published case 00005 gained signed output proofs at −40, −15, +15, +40 and +59 minutes. Including epoch, each of six eccentric anomalies has an absolute bound of 10⁻¹⁵ rad. An independent Rust consumer used bisection and true anomaly over 1,441 epochs. Maximum position and velocity difference norms rounded up to 6.25505 × 10⁻¹¹ km and 4.25029 × 10⁻¹⁴ km/s. These compare two calculations. Source TLE and physical orbit errors are outside the proofs.
- Replay showed a 1 ns early epoch from the binary fractional day for 00005. Exact decimal ticks restored bitwise agreement at all five engine calls. At the binary64 predecessor of 1 for eccentricity and 10⁻¹² rad mean anomaly, 32 stages could not establish 10⁻¹⁵ rad. The tool withheld certification and rejected a mixed batch without returning partial evidence.
- Reproduced and corrected time offset overflow, the invalid 1900 leap day, Gregorian inversion in 1500 and rounded interpolation ties. Reviewed SPK 9/13 and OEM node selection scales separately. Read-only MCP matched all 36 scoped statements and input digests. Strict mode still reports five unregistered frame functions and zero complete proofs.
- The offline tool adds allowlisted integer arithmetic dependencies. Runtime uses workspace Chrono. Lean and witness generation remain outside the product.

## P2ap implementation plan · Coordinates and frame evidence

1. Trace the Earth-fixed inverse, precession angles, mean obliquity, equation of equinoxes and frame bias. Check rotation direction, model epoch and time argument against public definitions and independent references.
2. Check WGS84 inversion on the axis, at the centre, in the interior with ambiguous solutions and at convergence limits. Establish Rust regressions on published points and analytic boundaries before writing scoped Lean claims. Record residuals, uniqueness and floating-point error separately.
3. Synchronize the formula registry, knowledge pack, read-only MCP and Skill. Repeat the public function audit while keeping project-wide inventory and implementation proofs separate.

### P2ap acceptance record

- At z = 0 and p = ae²/2 the previous inverse returned zero latitude despite two equally close feet at a shorter distance. Both library and independent Rust tests reproduced it. Requiring h > −N(1−e²) now rejects that branch. The former forward site routine folded invalid latitudes onto a plausible location. It now calls the registered public formula and its legacy vector interface reports nonfinite components for invalid inputs.
- Inverse conversion of the WGS84 part of the [EPSG 9602 North Sea example](https://epsg.io/9602-method) differed from the published latitude, longitude and height by approximately −0.00004727 arcsec, −0.00010853 arcsec and +0.001874 m. Rounding of the published coordinates prevents interpreting this as algorithm accuracy. Independent Rust bisection on the closest-point multiplier for 361 ISS ITRF positions gave maximum latitude and height differences rounded up to 2.23 × 10⁻¹⁶ rad and 2.22 × 10⁻¹² km. Longitude shares atan2 and has no independent accuracy result. The saved project uses Bulletin A predictions for polar motion and UT1. These inputs do not establish observed truth. Read-only MCP matched all 361 CSV rows and the first, middle and last individual subpoints.
- P03 angles use independent integer coefficients at −2, −1, 0, 1 and 2 TT Julian centuries. These are formula consistency tests. The classical equinox term and the CIO model have separate entries. See [formal methods](../../formal-methods.md) and the registry for scope, remaining obligations and callers.
- Read-only MCP matched the statements and digests of all 41 formulas. The public formula exception list is gone. Scenario and Satellite skills carry updated references. The six individual proofs retain their scopes. Strict checking still reports 41 missing Rust implementation proofs and incomplete project-wide inventory.

## P2aq implementation plan · Subpoint execution and evidence

1. Trace facility, target and satellite paths through the scenario API, basic and kinematic subpoints and LLA reports. Check failed inverses, polar longitude and geocentre conventions. Verify that error paths cannot produce successful coordinates.
2. Cite actual Earth-fixed inverse and rate projections with formula IDs, input digests, datum and unproved status. Distinguish stored site coordinates, fixed frames and CIO/EOP data. Associating a formula with an object skill gives no evidence of dispatch.
3. Replay pinned ISS, Earth orientation and analytic boundary cases in Rust, CLI and read-only MCP. Check provenance, units, sampling and failures before extending evidence to access events.

### P2aq acceptance record

- Compared rotating geodetic fields and rates with the [public STK LLA State definitions](https://help.agi.com/stk/SubSystems/dataProviders/Content/html/dataProviders/LLA_State~Vehicle.htm). Scenario and command paths reject invalid epochs, out-of-range sites and failed inverses. Analytic checks cover the centre, the equatorial ambiguity region and both poles. Vallado 00005 exercises TLE source and epoch identity.
- Basic subpoints distinguish stored sites from satellite inversion. Kinematics and LLA also identify velocity projection and, for a site mount, the forward transformation. Sensors inherit the mount position. Read-only MCP resolves the formula IDs and digests through `knowledge.search`. Knowledge version 88 includes the updated object skills.
- Rechecked SHA-256 for the same P2ai project, NASA ISS OEM XML and IERS Bulletin A used in P2ak. An independent Rust consumer compared individual states, the track and read-only MCP at 361 instants over 24 hours including both ends at 240 s spacing. CLI CSV data rows matched the archive exactly. Both subpoint modes agreed at the first, middle and last epochs. The previous digest failed before file creation. The new digest is `ce964b5c24c40067d3e22a683477a3987f1386e9f986b3f55005e7bb3c135d45`.
- An independent ellipsoid normal solution on the same ITRF positions differed by at most 2.776×10⁻¹⁵ rad and 2.615×10⁻¹² km in height (rounded up). These are differences between geometric methods. Polar motion and UT1 include predictions. Orbit accuracy and STK agreement remain unmeasured. Lean rechecked 41 scoped theorems and six individual output certificates. Strict checking reports 41 missing implementation proofs and incomplete project inventory.

## P2ar implementation plan · Access events and formula evidence

1. Trace visibility, local angles, range rate and constraints through `access.compute`, `timeline.compute` and reports. Document sampling, boundary refinement, clipping and outstanding proof obligations.
2. Write failing cases before attaching evidence to geometry actually evaluated. Distinguish instant geometry, event intervals, pointing and search completeness. Retain step, tolerance, time scale, provenance and prediction flags.
3. Replay the pinned ISS OEM and ILRS YARL site project through Rust, CLI, read-only MCP and timeline. Check grazing geometry, endpoints and undefined angles on analytic boundaries. Same-model replay cannot establish STK agreement or missed-event rates.

### P2ar acceptance record

- Use [STK Access Options](https://help.agi.com/stk/Content/stk/tools-01a.htm) to distinguish discovery steps from event time convergence and [Access data providers](https://help.agi.com/stk/Subsystems/dataProviders/Content/html/Access.htm) to distinguish intervals from look directions. AER is limited to simultaneous geometric data in local ENU at stationary Earth sites. STK numerical agreement remains unmeasured.
- The old library classified a diametric surface chord as clear and accepted a 10⁻¹³ rad offset in a zero-angle cone. Access now calls the same Rust formulas while retaining the 1 mm scaled equatorial allowance. Cases include tangency, surface endpoints, coincidence, vertical rays, narrow cones and invalid inputs. Lean 4.7.0 with pinned mathlib4 checked a constrained quadratic minimum and a vector sum of squares. Scaling, floating point, angular branches, pointing, filters and search completeness remain open.
- Replayed the P2ai project with the same NASA ISS OEM, IERS Bulletin A and CIO tables as P2ak. The 24 hours from 2026-12-18 12:00 UTC used 5 s steps and 0.001 s tolerance. YARL, GRZL and GODL had six intervals each. All 36 edges and brackets matched the archive. Independent 17 s and 3 s scans of the site horizon plane and subsequent refinement gave a maximum difference of 0.00030161067843437195 s from the selected bracket midpoints. These checks share source data, time and parts of the frame implementation. Polar motion and UT1 include predictions. The difference cannot bound physical errors.
- The external Rust consumer and read-only MCP agreed on all three timeline tracks. Rust, CLI and MCP matched on one YARL pass and 20 AER rows over the first 200 minutes. Access used 2576 station rate probes and zero explicit range rate filter evaluations. Test apertures model geometry only and make no claim about real ISS instruments. The old digest failed before file creation. Knowledge version 89 binds the new theorems. All 361 LLA data rows stayed unchanged with updated digest `eae13d303c749cf416760d0c7f14c86949fbd19bdc1512c83ddd9819c3e997ea`.

## P2as implementation plan · Event boundaries and timing errors

1. Audit time quantization, bisection brackets, single touches and domain clipping across access, timeline and reports. Construct checkable counterexamples covering TAI nanoseconds, negative offsets and indivisible intervals.
2. Distinguish detected brackets and midpoint error. State bounds only when their hypotheses hold, add mathlib4 theorems for the real arithmetic and retain floating-point and completeness limitations. Share evidence across Rust, MCP, skills and exports.
3. Compare edges, durations, totals and cross-track overlaps for the pinned three-site mission. Keep step and tolerance explicit and identify same-model replay checks.

### P2as acceptance record

- Follow [STK Access Options](https://help.agi.com/stk/Content/stk/tools-01a.htm) in separating discovery steps from time convergence for detected events. Two regressions failed before the fix. The timeline accepted a modified bracket width. Refinement repeated an evaluation when only two TAI ticks were distinct and the minute width still exceeded tolerance. Required refinement now fails if it cannot advance. A single touch needs a second visible instant to yield a window.
- A separate regression reproduced a panic when a positive offset carried a portable epoch beyond serializable seconds. The timeline now checks portability before converting any epoch to JSON and rejects this result.
- `access-bracket-tai-v1` quantizes the minute midpoint through the scenario clock and measures the farther endpoint distance. A clip fixes one endpoint with null radius. Duration bounds require the corresponding transitions to lie in their brackets. See [formal methods](../../formal-methods.md) for the two new theorems. Lean checked 43 scoped propositions and six individual outputs. Search completeness, floating-point correspondence and end-to-end execution remain open.
- Replay the pinned P2ai project, NASA ISS OEM, CIO tables and IERS Bulletin A with predicted polar motion and UT1. The 24 hours from 2026-12-18 12:00 UTC used a 5 s step and 0.001 s tolerance. Separate 17 s and 3 s grids used 27 halvings. All 36 edges at three sites passed the conditional checks. The largest absolute minute-midpoint difference from the 3 s reference roots was 0.00030161067843437195 s. This comparison shares inputs and part of the frame implementation. Physical accuracy and STK agreement are unmeasured.
- An external Rust consumer checked the read-only MCP timeline edge by edge. YARL, GRZL and GODL each had six windows with estimated TAI totals of 3051854248047, 3633679809570 and 3577272949220 ns respectively. The largest width was 610352 ns and the largest conditional radius was 305176 ns. An independent sweep of integral endpoints found 10262807006837 ns of union, 76137192993163 ns of gaps and zero overlap of two or more stations. Union and gaps differed from the floating totals by about +1.07 and −1.08 ns respectively. This case cannot exercise positive overlap.
- Knowledge version 91 exposes both proof inputs by formula ID. Rust, CLI and read-only MCP matched one access window and 20 AER rows for the first 200 minutes at YARL. Stale digests failed before writing. The 361 LLA samples at 240 s spacing retained their numeric values.

## P2at implementation plan · Multi-track durations

1. Audit rounding, endpoint conventions and provenance across timeline, interval reports and exports. Reproduce the P2as discrepancy. Use analytic cases for touching, coincident and signed intervals and duplicate members. Keep mission checks separate.
2. Compute per-track totals, union, intersection, gaps and distinct simultaneous objects on one TAI grid. Handle zero widths and quantization conflicts explicitly. Add mathlib4 interval identities and align Rust, MCP, skills and exports.
3. Replay the three sites and check segments and duration conservation. Look for a public, licensed mission interval with positive overlap. Record source digests and scope. Keep missing evidence unverified.

### P2at acceptance record

- The STK [time interval operations](https://help.agi.com/stk/content/stk/timeTool.htm) and [At Least N](https://help.agi.com/stk/Content/chains/constellation-02.htm) informed separate all-track and distinct-object semantics. Map endpoints to one TAI nanosecond grid before computing positive durations, track totals and set operations. Merge touching intervals and give no duration to isolated contacts. Reject distinct endpoints that quantize to the same tick. Regression cases cover 4096 discrete configurations, signed offsets, integer limits and quantization collisions.
- Replayed the P2ai project at the P2as step of 5 s. All 36 edges of 18 windows matched the archive. The union of 10262807006837 ns and gaps of 76137192993163 ns sum to exactly 24 h. Changes from the floating totals were +1.068359375 and −1.078125 ns respectively. No two sites overlapped.
- Positive overlap used the separate P2ab configuration at 60 s, with the ISS OEM and IERS A hashes and approximate ILRS sites recorded there. Four tracks for GRZL, ZIML and MATM include hidden ZIML and a second MATM track with a 5° elevation mask. An independent refinement using the same model differed by at most about 0.4341 ms across 52 edges of 26 windows. Both replays cover one day from 2026-12-18 12:00 UTC, with a tolerance of 0.001 s and predicted polar motion and UT1.
- An independent Rust consumer counted distinct active sites between adjacent endpoints. At least 1, 2 and 3 sites yielded 7, 7 and 6 windows totaling 4748109741210, 3707478332520 and 2855926208497 ns. All four tracks overlapped for 2415510864259 ns. Gaps totaled 81651890258790 ns. Counting MATM twice overstated the two-site duration by 72274475098 ns. Checked Rust, command, read-only MCP tasks and CSV. Rechecked one YARL access window, 20 AER rows and 361 daily LLA samples.
- Fixed desktop rejection of valid previews due to floating minute subtraction. The four-track view shows the first duration row in Chinese dark mode at 1600 × 1000 and English light mode at 1472 × 960 for minutes 905 to 930.
- Knowledge pack 92 connects `access.interval.accumulate` to `Stkcraft.interval_accumulation` for split additivity and the coverage and gap invariant on integers. Lean checked 44 scoped theorems and 6 individual output certificates. Quantization, the sorting sweep and complete Rust algorithms remain unproved. Strict checking still fails. The modeled results do not establish observational accuracy, detection completeness or STK parity.

## P2au implementation plan · Web timeline and scenario consistency

1. Audit Rust Web/WASM checks on the scene, track sources, algorithm versions and TAI fields. Reproduce risks using obsolete formats, inconsistent totals and responses from a different scene.
2. Share Rust integer timing checks between remote preview and export. Reject missing or contradictory evidence and identify when old data needs recomputation.
3. Replay both cases above and inspect hidden tracks, duplicate sites, empty results and scene changes. Record native tests, WASM builds and actual browser execution separately.

### P2au acceptance record

- Used P2at `tracks.json` (SHA-256 `f1ce68a79e7212fbf5394ec1daa3f25f627a90cae41070bad1972784fb5c7f8f`) and `timeline.compute.json` (`a51b51ee6f2d0066f1c68ac065c8547d118a480d52a5721f1cecd47064beeedf`). Digests cover archived bytes, including whitespace in the first file. P2at inputs and limitations apply.
- Before the fix the two MATM sources were reversed relative to the saved tracks, causing the viewer to reject the original response. Changing only source order made it pass. Edits to either union total also passed. After pairing directed endpoints and solve identities one to one, another failure exposed swapped rows with different filters at one site. The viewer now checks `TrackFilters::constraints` for each lane. Source order alone is immaterial.
- Native and Web clients share the solve and report identity code. Before display and download encoding the viewer checks the snapshot, scene epoch and range, access events, source totals, formula, per-window ticks, series totals, longest intervals, union and gap partition, threshold and members. Changed digests, shifted epochs, swapped masks, a missing scene and the P2ae archive failed. Altered payloads test rejection only. The client runs no propagation, root search or independent set classification.
- Windows native Rust tests, native and WASM Clippy, a release WASM build and matching bindings passed. A local Rust/WASM harness replayed both archives in the in-app browser. Light mode showed four European tracks, 26 windows, hidden ZIML and seven two-site intervals. Dark mode showed three CIO tracks, 18 windows and no two-site interval. Union labels read 79.14 and 171.05 minutes. Both results round-tripped through the download encoder in WASM. Reset cleared the result. Online tasks, mutual TLS, browser file saving and STK accuracy were not measured in this iteration.

## P2av implementation plan · Distinguishing Web tracks and validating online results

1. Inspect same-name tracks, hidden sources and derived intervals with the P2at four-lane project. Reproduce ambiguous filter labels and check narrow layouts and keyboard focus.
2. Use existing SVG controls and hover descriptions to distinguish filters. Expose server-provided union, intersection, gaps and distinct-site coincidence lanes on the common ruler. Keep all operations read-only and all solving on the backend.
3. Replay both fixed cases. With a trusted same-origin session, compare browser downloads with task results and an independent Rust client. Report local replay, end-to-end transport and physical accuracy separately.

### P2av verification record

- Consulted the public STK descriptions of [access](https://help.agi.com/stk/Content/stk/tools-01.htm) and [time interval operations](https://help.agi.com/stk/Content/stk/timeTool.htm). The two MATM tracks lacked a 5° filter hint and empty coincidence results had no selectable lane. Existing SVGs, hover text and keyboard hints distinguish filters. Source and read-only result rows share a ruler and playhead. Only source rows move. The browser uses validated server intervals without recomputing sets.
- Checked both P2at responses against the P2au archive hashes. Europe had 26 windows on four tracks. Union, intersection, at least two sites and gaps had 7, 6, 7 and 8 intervals. Intersection totalled 2415510864259 ns and two-site access 3707478332520 ns. The CIO case had 18 windows, zero intersection or two-site matches and 19 gaps. Checked start and stop TAI minutes and nanosecond duration for every row. Empty and unrequested series remain distinct.
- A separate Rust project used the public engine with P2ab ISS OEM, approximate ILRS sites and IERS A. It ran Europe over one day and the first hour with no threshold, at least two and at least three sites. All first-hour cases had no windows and 3600000000000 ns of gaps. For native Web tests set `STKCRAFT_P2AT_DIR` and `STKCRAFT_ISS_TIMELINE`, then run `cargo test -p stkcraft-web --lib -- --include-ignored`. Native and WASM Clippy, a release WASM build and matching bindings passed.
- Local Rust/WASM replay exercised the Web validator, rendering, event handling and downloads without launching a compute service. Checked both themes, automatic paging and keyboard focus on the seventh clip, reordering, hiding, solo, playback, zoom and reset. Ruler labels overlapped at 320 pixels and 16× zoom. Ruler width now controls tick density. Retested that case and inspected the 375 and 768 pixel layouts. Rust compared two rounds of saved downloads byte for byte. Europe matched the separate consumer's compact encoding at 46270 bytes with SHA-256 `28fbd4ecb19b791fcf2bc6ec47b15cb6e30c7f83021d43b714e6645b9d971e95`. CIO matched P2at `timeline.compute.json` at 37987 bytes.
- A trusted same-origin session was unavailable. Online jobs and mutual TLS remain pending. Polar motion and UT1 include predictions. Display and export checks cannot determine physical errors, missed events or STK accuracy. No new scientific algorithms or broader mathlib4 proofs.

## P2aw implementation plan · Trace timeline windows to event evidence

1. Compare `access.compute`, `timeline.compute` and `report.preview` for the same endpoints under different filters. Reproduce any missing or mismatched source identities, crossing brackets and clipping flags.
2. Link validated source windows to access events. Distinguish search brackets, analysis limits and unverified accuracy. Never assign one source window's error bound to a derived interval. Reuse Rust APIs and formula evidence.
3. Check Rust, MCP and browser readings against both inputs and the first-hour gap. Resume P2av online checks once a trusted same-origin session is available. Record downloads and task transport separately.

### P2aw verification record

- The public [STK access settings](https://help.agi.com/stk/content/gettingstarted/GetStart_AccessDefaultTable.htm) informed the distinction between sampling step and convergence tolerance. Physical accuracy is a separate question. Initially the first GRZL window omitted edge details and a changed radius passed with a recomputed digest. Rust and Web now check TAI, clips, filter indices, widths, radii, duration bounds and track totals against the existing `access.event.bracket` and `access.window.duration` records. Altered responses serve only as rejection tests.
- A separate Cargo project compared the public Rust engine with read-only stdio MCP on both P2at ISS inputs via `timeline.compute`, per-track `access.compute` and pinned `report.preview`. Europe produced 26 windows over one day, none in the first hour and 4 over minutes 818 to 819. The CIO day produced 18. The 15 source tracks contained 48 windows, 89 crossing edges and 7 clipped edges. Both interfaces rejected the MATM digest without the extra elevation filter on the 5° track. Projects stayed byte-identical. The consumer also called `checked_access_events` on all four results and checked radii and duration limits by subtracting raw integer TAI instants.
- For the partial ZIML window the initial elevation mask crossing had a bracket width of 915527 ns and a radius of 457764 ns. The end was fixed. Duration was 41257781982 ns with conditional limits of 41257324219 and 41258239746 ns. Set both P2av inputs and point `STKCRAFT_P2AW_DIR` to the compact results before running `cargo test -p stkcraft-web --lib -- --include-ignored`. SHA-256 for `clip.json` is `794b41af9924aee1b6b939274d4a30a446426915c460f5f94dd40cd56b235f96` and for `first.json` is `62a7d2e6d5846edf7c5a987a85c9ec5ee3b5b4349cafbbbdc659665d0fd1806e`.
- Local Rust/WASM browser replay covered keyboard and cursor changes, two filters on one site, aggregate selection, one and two fixed edges, empty windows and a 360 px dark layout. Native and WASM Clippy, release WASM and binding generation passed. No trusted same-origin session was available for live jobs and mutual TLS. Site positions are approximate and IERS A includes predictions. No new STK measurements or broader mathlib4 proofs. Physical accuracy and missed events remain unverified.

## P2ax implementation plan · Trace native timeline windows

1. Compare native selection and source identities with Web and read-only MCP on the same ISS projects. Check for stale details after reordering, recomputing and switching filters on the same site.
2. Reuse the checked Rust structures for on-demand native search brackets and analysis clips. Keep zero detections distinct from missing evidence. Do not solve access in the UI.
3. Check TAI and duration against all four P2aw records and test keyboard navigation, narrow layouts and track changes. Validate online transport separately when a trusted same-origin session is available. Record STK measurements independently.

### P2ax verification record

- Swapping the two MATM rows in the P2aw clip response initially published an incorrect pairing. A second test found no inspectable nanosecond duration for a doubly clipped window. A source, filter or timing mismatch now prevents replacement of the batch. Modified rows are only rejection tests.
- Native `intervals::Evidence::events()` and Web share P2aw boundary checks. The clock button or B shows the active source event. A gap or combined series removes the details. A scene change invalidates the evidence. The inspector neither solves access nor edits the scenario.
- Fresh `timeline.compute` results from all four projects matched the archived read-only MCP structured results. Europe yielded 26 windows over the day, none in the first hour and 4 over minutes 818 to 819. The CIO day yielded 18. An independent Cargo consumer read the same 15 tracks, 48 windows, 89 crossings and 7 clips. Native tests compared integer TAI values, duration bounds, digests and each duration at the playhead. Tests covered reordering, recomputation, scene edits, pointer input and keys. Offscreen Vulkan checks covered the 1472 px workspace and 1152, 960 and 384 px timelines. Compact layout restored the missing CIO digest in the 850 × 600 test. Clippy passed for all WASM targets of both UI crates after restricting desktop export helpers to their tests' platforms.
- Set `STKCRAFT_P2AW_DIR` to the four compact captures and one corresponding `case-<tag>-*.stkcraft` per European case. Set `STKCRAFT_IERS_A`, `STKCRAFT_CIO_DIR` and `STKCRAFT_ISS_CIO_PROJECT`. Run `cargo test -p stkcraft-ui-egui --lib timeline_tests::bounds:: -- --include-ignored --test-threads=1`. Site positions are approximate. Polar motion and UT1 include predictions. This run used archived MCP replies. No live transport, mutual TLS or STK run. No new algorithm or extension of proof scope.

## P2ay implementation plan · Trace combined window edges

1. Compare P2aw source windows with union, intersection, gaps and distinct-object coincidence. Identify edges with one or several source events at the same instant and those fixed by the analysis period.
2. Use exact TAI and directed source identities in shared Rust to describe membership changes with bounded work and output. Deduplicate filters on the same site and distinguish membership changes from threshold changes. Do not assign a source search radius to a combined window.
3. Check hidden tracks, reordering, empty results and simultaneous edges on the same inputs across Rust, read-only MCP, native and Web. Record the formulas and their proof scope. Verify online transport separately when a trusted same-origin session becomes available.

### P2ay verification

- The Web client previously accepted the six European full intersections in place of the seven distinct-object windows. The query digest and duration range checks still passed. The negative test exchanges two real archived series only to check rejection. Both backend and Web now check each opening and closing against the original solves. Display order cannot identify a solve.
- With unchanged P2aw inputs, an independent Cargo project and read-only stdio MCP ran `timeline.compute` with `includeTransitions`. Their structured responses agreed in all four cases. Removing the optional field recovered the exact P2aw bytes. Desktop recomputation also matched P2aw. Including both analysis limits, Europe had 54 grouped TAI instants, 12 without lane openings or closings. CIO had 38, the first hour had two and the clipped case had three. Three tracks initially represented two counterparts. Hidden ZIML joined at 49098742218018 ns, opening only the full intersection. All four tracks were clipped at the end. Neither limit of the first-hour gap had a source crossing.
- Put compact JSON replies in `STKCRAFT_P2AY_DIR` as `europe.json`, `cio.json`, `first.json` and `clip.json`. Repeat the clipped request with only `name` and `includeTransitions: true` for `plain.json`. The [Web regression](../../../../apps/stkcraft-web/src/tests.rs) pins their digests. Keep the P2at, P2aw and P2ax variables, run `cargo test -p stkcraft-web --lib -- --include-ignored` and repeat the native P2ax command. The Web test checks containment on both sides of every instant using original integer TAI timestamps, source identities, directions and clips. Inspected native light and dark themes, a 384 px layout and local WASM replay. After local module load failures, verified the browser with web-target bindings and a reload. No live HTTPS or mutual TLS run.
- `access.interval.accumulate` covers integer duration additivity. The separate [Stkcraft.timeline_group](../../../../xtask/src/proofs.rs) proposition and axiom audit under `cargo xtask lean` cover the grouped removal and addition rule, the image of a duplicate member and threshold changes. The `finiteSetLemma` reference pins a separate proof text digest and toolchain. Existing numerical formula citations are unchanged. Sorting, time quantization and Rust correspondence remain open. Strict verification still fails. Site coordinates are approximate and IERS A includes predictions. No missed-event, physical accuracy or STK equivalence claim.

## P2az implementation plan · Deliver timeline tasks with source changes

1. Compare synchronous results, Rust background tasks and read-only MCP tasks on the same projects. Check request options, revisions, progress, output limits and retention. Measure elapsed time and response sizes.
2. Exercise cancellation, changes to the saved view, scene replacement before retrieval and repeated retrieval. Reproduce any stale publication or truncation before correcting the shared implementation.
3. Check caller behavior on success, cancellation, expiry and capacity failures. Verify that the current scene and previously valid results are preserved. Verify live delivery separately when a trusted same-origin session is available.

### P2az results

The ISS clip exposed an admission bug. Submit a task, wait 500 ms without polling and submit again. The original implementation accepted the second job and published the first. Cancelling the first then returned `-32602`. Admission now reads the registry without polling any worker. The same test returned `-32001` and the original task was cancelled. See [MCP](../../mcp.md) for publication and expiry.

Reused the four P2ay projects and five queries, including the clip without a member threshold. An independent Cargo consumer ran `Engine::execute`, `LocalClient::submit` and both forms of read-only stdio MCP. All compact results, including the text and structured replies, matched the P2ay files byte for byte. Each session opened a project and rebound the pinned IERS A file before timing. The CIO case also bound its reference tables. The following are individual Windows release-build observations. Rust polling slept 1 ms between attempts. MCP waited the advertised 250 ms before each status check. Task times include submission through retrieval. Task bytes include the JSON-RPC envelope without the line terminator.

| Query | State calls | Result B | Task reply B | Rust sync ms | Rust task ms | MCP sync ms | MCP task ms |
|---|---:|---:|---:|---:|---:|---:|---:|
| clip | 48 | 20944 | 44487 | 1.386 | 1.853 | 2.809 | 252.331 |
| first | 1014 | 16222 | 34439 | 4.184 | 5.527 | 6.269 | 251.830 |
| plain | 48 | 20451 | 43445 | 0.710 | 1.154 | 2.041 | 252.425 |
| europe | 22234 | 58356 | 123927 | 62.935 | 62.542 | 89.768 | 255.635 |
| cio | 110144 | 46562 | 98846 | 15194.211 | 18851.597 | 19993.749 | 19290.749 |

- The Rust task snapshot stayed at scene revision 3. A visibility edit changed only the client revision. Opening the first-hour project advanced the scene revision to 4. Both edits before publication yielded `Stale` without a result. A running Europe job was cancelled after observing 324 calls. Its terminal count was 336. A second terminal Rust poll was rejected. MCP repeated the original result without changing the project.
- The CIO job required 77 status reads. Its last observed working count was 108704. A separate cancellation after 2088 calls returned `analysis_cancelled`. A requested 1 ms lifetime was clamped to 1000 ms. After expiry all three handle operations returned `-32602` and the earlier cancellation remained retrievable.
- A 33rd submission returned `-32001`. The 32nd remained cancellable and expiry released its slot. In another session, one Europe result and ten ISS tracks (`propagate.track`, ICRF, minutes 0–166.65, step 1 s, 10000 points each) occupied 71603150 encoded bytes using the stored null request ID. Reserving another 64 MiB would exceed 128 MiB. A new timeline was refused and the first result replayed unchanged. No single timeline reached the 64 MiB limit.
- With the pinned P2aa files run `cargo test --release --locked -p stkcraft-cli --test cli native_task_stdio_matches -- --ignored` for the separate ISS regression and `cargo test --locked -p stkcraft-mcp` for registry checks. Approximate sites and predicted Earth orientation still apply. No new solver, proof of physical accuracy, STK comparison or live HTTPS/WSS measurement.

## P2ba implementation plan · Recovering a timeline task after interruption

1. Trace the existing Rust server, native client and WASM validation paths. Replay the P2ay result bytes offline and check task identity, snapshot, query and terminal progress across reconnects.
2. Exercise retained and replaced tickets, session changes, lost progress and cancellation. Reproduce any incorrect adoption before changing shared logic. Keep the last valid display and prevent implicit resubmission.
3. Measure elapsed time and memory with reproducible inputs. Distinguish stored bytes from peak working set. Report offline checks separately from any authorized same-origin mutual TLS test.

### P2ba results

Before the fix a new handshake could accept a delayed ISS result after the server returned 404 for its ticket. A late acceptance could overwrite a newer ticket. Starting a recomputation also discarded the last checked browser result. The [recovery protocol](../../runtime-and-data-services.md) now checks the original request bytes and retained ticket. The browser replaces the display and download only after validating the new query and evidence. The client keeps recovery state in memory.

Reuse the P2ay NASA ISS OEM, approximate ILRS sites, IERS A including predictions and four P2az projects. Explicit cubic Hermite interpolation is still required for this OEM with no declared method. Set `STKCRAFT_P2AZ_DIR` to the three European projects and `STKCRAFT_P2AY_DIR` to the five archived JSON results. Set `STKCRAFT_ISS_CIO_PROJECT`, `STKCRAFT_CIO_DIR` and `STKCRAFT_IERS_A`. Run `cargo test --release --locked -p stkcraft-server --bin stkcraft-server -- --include-ignored --test-threads=1 --nocapture`.

- Each case submits once, discards acceptance, reconnects and verifies the original request. A different request returns 409. After discarding the first terminal download, a second reconnect and verification retrieve the same cached allocation. The entire terminal progress record matches the notice. All five results match the archives byte for byte. The CIO case requires resynchronization when replaying from zero after the 64-notice window.
- Single optimized Windows run in process. Ready time runs from submission to terminal notice, including the first recovery, mismatch check and 10 ms sampling waits. Resume time includes the second handshake, verification, retrieval, decoding and byte comparison after the first download. Retained bytes include the envelope and vary with session ID length. No network time is included.

| Query | Ready µs | Resume µs | Notices | State calls | Retained B | Result B |
|---|---:|---:|---:|---:|---:|---:|
| clip | 11137 | 487 | 2 | 48 | 21318 | 20944 |
| plain | 10955 | 577 | 2 | 48 | 20825 | 20451 |
| first | 10792 | 374 | 2 | 1014 | 16598 | 16222 |
| europe | 64146 | 1987 | 7 | 22234 | 58733 | 58356 |
| cio | 11830605 | 1473 | 1133 | 110144 | 46940 | 46562 |

A separate five-case run measured a Windows peak working set of 49582080 B using a matched process ID. This covers the whole test process before the late acceptance guard was added. It does not establish per-request memory use.

The offline Linux x64 release run passed 3 native client, 12 server and 9 web tests, including all five byte comparisons. Only the OEM path in temporary project copies was relocated. Reversing the substitution restored the exact original bytes. The ARMv7 check covers the shared API only. The offline WASM preview retained the prior clip after rejecting a different query, including at 384 px. No authorized live HTTPS/WSS recovery test, STK comparison or physical accuracy measurement. The solver is unchanged. The strict proof gate still reports 44 algorithms lacking full refinement proofs.

## P2bb implementation plan · Consistent terminal notices and result limits

1. Trace response encoding, terminal retention and publication of progress events. Check whether a successful notice can precede a failed download.
2. Replay the original ISS results with a test-only response budget at the encoded size and one byte below it. Cover repeat GET, cancellation and reconnect. Keep the production limit unchanged.
3. Compare the progress and retained response on both sides of the boundary. Report reduced-budget tests separately from any actual 32 MiB response or live measurement.

### P2bb results

The ISS clip and the YARL ground track both reproduced a replayed `Completed` after a 413. The server appended progress to the event history before encoding the task response. It now publishes only deliverable updates. If a retained response exceeds the budget, a new or resumed subscription requires resynchronization. After verifying the ticket, GET returns the retained `413 response_limit` with no partial result.

Repeat the P2ba server command with the same inputs. The optimized Windows and offline Linux x64 runs each passed all 14 tests in the server binary. Each case first measures the complete response, then uses that exact byte budget. The five ISS outputs still match P2ay byte for byte. The following measurements count the JSON envelope, whose size varies with session ID length.

| Case | Windows B | Linux x64 B |
|---|---:|---:|
| clip | 21318 | 21318 |
| plain | 20825 | 20825 |
| first | 16598 | 16598 |
| europe | 58733 | 58733 |
| cio | 46939 | 46940 |
| YARL | 6512 | 6512 |

Reducing the budget by one byte produced the same 50-byte error whether GET or event sampling observed completion first. Resuming from zero or the last sequence required resynchronization. Cancellation of the finished task returned 409 and left the retained error intact. A new request cancelled before publication returned matching cancellation progress by both channels. Only test builds can reduce the budget. No actual 32 MiB timeline, live network test or STK measurement. No solver change.

## P2bc implementation plan · Trace timeline duration evidence

1. Trace `access.interval.accumulate` from Rust through the timeline and report callers and the knowledge pack. Compare its actual assumptions with the pinned mathlib4 statements and the scope of `Stkcraft.timeline_group`.
2. Replay the P2ay ISS intervals on the TAI nanosecond grid. Independently check grouping, disjointness, per-span widths and sums, including repeated sources. Separate rejected inputs from scientific reference cases.
3. Expose any missing evidence to Rust and AI callers. Record theorem checks, exact case certificates, numerical comparisons and missing refinement proofs separately. Do not promote a full algorithm on the strength of finite examples.

### P2bc results

`Series::from_windows` and the set sweep in `stkcraft-report` use `accumulate_interval_ns` on signed TAI offsets. Both `timeline.compute` and access `report.preview` cite the formula. The proof of an integer split assumes order. The grouped update lemma treats simultaneous edges and duplicate member votes. Neither establishes the entire sweep. The original knowledge result lacked the grouped lemma citation. The read-only MCP now returns it for `access.interval.accumulate` with the limits of local proofs.

Reuse the five P2ay archives and the digests pinned in `crates/compute-api/tests/timeline_durations.rs`. Keep the original approximate ILRS sites, predicted EOP and explicit cubic Hermite choice. With `STKCRAFT_P2AY_DIR` set, run `cargo test --locked -p stkcraft-compute-api --features access-evidence --test timeline_durations -- --include-ignored --nocapture`. The independent check subtracts the epoch from each original TAI estimate, sorts distinct endpoints including the analysis limits, and tests whole-span inclusion by source. It does not use the production sweep or summation for its reference values. The European day includes 12 elementary spans with duplicate member votes. The dash means no threshold was requested. Certified rows include all source and derived intervals.

| Case | Source rows | Endpoints | Certified rows | Union ns | Intersection ns | Gaps ns | Coincidence ns |
|---|---:|---:|---:|---:|---:|---:|---:|
| clip | 4 | 3 | 7 | 60000000000 | 41257781982 | 0 | 60000000000 |
| plain | 4 | 3 | 6 | 60000000000 | 41257781982 | 0 | — |
| first | 0 | 2 | 1 | 0 | 0 | 3600000000000 | 0 |
| europe | 26 | 54 | 54 | 4748109741210 | 2415510864259 | 81651890258790 | 3707478332520 |
| cio | 18 | 38 | 55 | 10262807006837 | 0 | 76137192993163 | 0 |

- The separate [local proof](../../formal-methods.md) run checked five integer declarations covering 123 rows across 38 series. All five axiom lists were empty. An independent Cargo project matched each series and SHA-256 to the Lean declarations and original bytes. The Windows and Linux x64 replays passed. The shared interface compiled for WASM and Linux ARMv7.
- Rejection tests used a mismatched digest, a duplicate key and 15 deliberately damaged fields with recalculated digests. No rejection supplied a reference value. An incorrect digest emitted zero certificate bytes. The registry still has six Kepler output records. Strict verification reports 44 algorithms without full refinement proofs. No new physical or STK accuracy claim.

## P2bd implementation plan · Fixed-width interval arithmetic

1. Specify the signed endpoint and unsigned sum domains of `accumulate_interval_ns`. Separate the machine model, the mathematical width and correspondence with the actual Rust expression.
2. Check all sign cases, nonpositive intervals, exact saturation and overflow in the pinned formal environment. Exercise the Rust boundaries independently and replay the P2bc archives.
3. Bind the additional evidence to the implementation and knowledge queries. Check for stale evidence on changed inputs. Leave any unverified correspondence explicit.

### P2bd results

- The [single-interval model](../../formal-methods.md) covers every `i128` endpoint and `u128` starting total. Pinned Lean 4.7.0 and mathlib4 checked the proposition and axioms of `Stkcraft.interval_u128`. The P2bc formula digest is unchanged. Read-only MCP and the Rust API expose the definitions, source hashes and open obligations.
- Ran `cargo test --locked -p xtask proofs::interval::tests -- --nocapture` on Windows and Linux x64. An independent Rust reference used arbitrary precision signed differences and sums. Each run covered 759 endpoint values, 14,087 pairs and 88,384 calls. There were 31,788 successes, 37,115 nonpositive intervals and 19,481 overflows. The exact maximum and one past it each occurred 6,664 times. These values test arithmetic only. Changes to the signature, comparison, width, addition, return order or binding digests were rejected.
- Replayed the five original P2bc archives on both platforms. A separate Cargo project called the public function and checked every accumulation step for 123 spans across 38 series. Replaying the five Lean instances in table order reproduced the exact certificate bytes with SHA-256 `4900aeb83a01d3a5c1b18727c291cb858976f8358e646fa063d07279a96785fa`. ARMv7 and WASM checks were compile-only.
- P2bc input limitations still apply. Equivalence to compiled Rust remains open. `cargo xtask mathlib --strict` reports 44 algorithms without full refinement proofs and an incomplete project inventory.

## P2be implementation plan · Partitioning the full domain into coverage and gaps

1. Inspect integer endpoints in the any and gap lanes of `timeline.compute`. Specify the domain, touching boundaries, edge gaps and empty lanes. Equal totals alone cannot rule out an overlap offset by an omission.
2. Use pinned mathlib4 to prove the partition and duration invariants for ordered sequences. Specify assumptions and how Rust checks them. Preserve replay of the five archives and existing certificates.
3. Independently check each adjacent span against P2bc source events. Use corrupted partitions that preserve totals only for rejection tests. Expose the scope in Rust, knowledge queries and read-only MCP. Keep geometric event completeness separate.

### P2be results

- [STK Time Tool](https://help.agi.com/stk/content/stk/timeTool.htm) describes ordered interval lists, union and difference. Compare `any` with its complement `gaps` in the analysis domain. The [partition check](../../formal-methods.md) uses half-open runs on one TAI grid. The report and archive verifier both check each run and retain independent source-event checks. An empty solution remains distinct from an unfinished solve.
- On Windows and Linux x64, `cargo test --locked -p stkcraft-mathlib --lib partition::tests` exercised all 65,536 pairs of subsets of eight ticks, the full signed range and row limits. The P2bc archive test found 2, 2, 1, 53 and 37 adjacent spans for clip, plain, first, europe and cio respectively. Coverage and gaps comprised 1, 1, 1, 15 and 37 merged runs. The first two archives have continuous coverage and the third has only a gap. For rejection tests only, shifted the first coverage run in copies of the last two archives 1 ns earlier without changing either total. Rust and Lean rejected both.
- In that order, `cargo xtask lean --partition` produced five certificates with combined SHA-256 `3124b6a8afc209a00431dc03e5a46c05b5c1cf5babba21ec28de37a7a92d2a09`. A separate Cargo project reconstructed all 55 runs from the originals and compared them to the proofs. Replaying `--timeline` reproduced the exact P2bc certificate bytes. Tested read-only MCP and checked ARMv7 and WASM compilation only.
- P2bc data limitations still apply. The theorem proves hit counts and conservation for given tags. Geometric classification remains open. The inventory is incomplete and the strict audit reports 44 registered algorithms without full refinement proofs. STK accuracy parity remains unmeasured.

## P2bf implementation plan · Filter timeline intervals by duration

1. Compare the STK Time Tool filtered interval list with Rust reports, `timeline.compute` and frontends that use source and combined lanes. Specify inclusive minimum and maximum durations and original row identity.
2. Implement a reusable non-destructive filter on checked TAI nanosecond widths and verify boundary semantics. Keep the complete unfiltered partition. Excluding a window from a view must never turn it into a gap.
3. Expose results and provenance through the common command, Rust and read-only MCP. Use actual durations in the five archives and adjacent 1 ns thresholds to check equality, empty results, source identity and backwards compatibility.

### P2bf results

- Following the duration filter in the [STK Time Tool](https://help.agi.com/stk/content/stk/timeTool.htm), `timeline.compute` selects each source, any, all, gap and optional coincidence lane independently with inclusive limits. Original windows, hidden sources and the full partition are retained. See [command and archive checks](../../runtime-and-data-services.md) and [proof scope](../../formal-methods.md).
- Ran `cargo test --locked -p stkcraft-compute-api --features access-evidence --test timeline_durations -- --include-ignored --nocapture` on Windows and Linux x64. In clip, plain, first, europe and cio order there were 8, 7, 8, 8 and 7 lanes with 7, 6, 1, 54 and 55 rows respectively. Each distinct elapsed time per archive supplied five queries for equality, lower limit, upper limit, lower limit plus 1 ns and upper limit minus 1 ns. Checked 445 queries independently from original endpoints. Equality matched each of the 123 rows exactly once. Modified copies with recomputed digests served only as rejection tests.
- An independent Cargo project recomputed all five requests and matched the original bytes after removing the index. Preserving JSON insertion order produced the same five index digests. Tested read-only MCP and web responses. ARMv7 and WASM checks cover compilation only. The input data and limitations from P2bc apply.
- `cargo xtask lean` checked the original ordinal, order, inclusive bounds and sum in `Stkcraft.duration_selection` for supplied integer widths. Event completeness and Rust refinement remain open. The inventory is incomplete and strict checks still flag 44 registered algorithms without full refinement proofs. STK numerical equivalence is unmeasured.

## P2bg implementation plan · Duration filters for native timeline layers

1. Review drawing, selection, navigation and shortcuts per lane. Specify how the view preserves the original numbering and full partition.
2. Reuse P2bf in Rust. Apply the VI standard to an SVG filter button, tooltip and resettable duration range. Support keyboard operation and empty results.
3. Verify hidden sources, lane changes, navigation, equality and reset using existing ISS projects. Review screenshots at multiple widths and check that omitted rows never become gaps.

### P2bg results

- The native timeline applies the minimum and maximum semantics of the [STK Time Tool](https://help.agi.com/stk/content/stk/timeTool.htm) using P2bf in Rust. Enter TAI seconds for comparison in integer nanoseconds. Rendering, snapping, clicks and navigation use matches. Pages use match order and details retain original ordinals. See [controls](../../runtime-and-data-services.md).
- Ran `cargo test --locked -p stkcraft-ui-egui --lib timeline_tests::bounds -- --include-ignored --nocapture` using the four pinned P2aw ISS results. Each lower limit was the first union width or the first gap width for empty coverage. In clip, first, europe and cio order these were 60000000000, 3600000000000, 598721008301 and 547806396485 ns. Matches were 5/7, 1/1, 30/54 and 43/55. Checked displayed original numbers on 36 pages for 31 lanes against independent endpoint differences and `timeline.compute`. A separate Cargo project checked ordinals and totals with `stkcraft_engine::intervals`.
- The hidden clip source and the intersection each include a 41257781982 ns window. Lowering the maximum by 1 ns excluded the intersection. Equality restored navigation. Hidden sources supplied neither visible boundary jumps nor snap targets. Selecting 600 through 3600 seconds in cio gave 12/19 gaps with original row 10 as the sixth match. Checked paging, stale gesture rejection, cancellation, reset on replay and revision changes, and unchanged CSV.
- Inspected offscreen Vulkan output on Windows at 384, 960, 1152 and 1472 pixels across Chinese, English, light and dark themes. P2aw data limitations apply. Lean checked the P2bf list theorem. UI behavior and Rust refinement remain unproved. Strict checks still flag 44 registered algorithms without full proofs. STK numerical equivalence is unmeasured.

## P2bh implementation plan · Duration filters for web timeline layers

1. Review Rust/WASM requests, cancellation, reconnection, export and response identity. Align units, inclusive bounds, empty matches and reset with the desktop.
2. Share Rust conversion and selection rules and the SVG control. Preserve layers, original ordinals, full partitions and download provenance. Reject stale responses.
3. Check the display against Rust and MCP with existing ISS results. Test equality, adjacent 1 ns limits, switching lanes, hidden sources, reset and download hashes. Review responsive layouts, themes and keyboard interaction.

### P2bh results

- First reproduced positive clips drawn despite an empty verified index for `maximumDurationNs = "0"`. Each complete lane now uses `DurationFilter::select` on the checked TAI bounds. Pages use match positions. Evidence uses original ordinals and follows interior changes as the cursor moves. Desktop and browser share `parse_duration_seconds`. Pending requests retain their identities. Stale replies and mismatched indices cannot replace the display or download.
- Point `STKCRAFT_P2AT_DIR`, `STKCRAFT_P2AW_DIR`, `STKCRAFT_P2AY_DIR` and `STKCRAFT_P2BF_DIR` at the corresponding archives. Set `STKCRAFT_ISS_TIMELINE` to the P2ae `timeline.compute.json` file. All 11 tests passed with `cargo test --locked -p stkcraft-web --lib -- --include-ignored --nocapture`. For five P2ay replies, subtract absolute TAI estimates for sources and signed offsets for combined rows. Each distinct duration supplies an equality, a lower and an upper limit, a lower limit increased by 1 ns and an upper limit decreased by 1 ns. This gave 445 cases and 3,365 lane comparisons. Five P2bf indexed replies also matched the original ordinals and total nanoseconds per lane. Tests pin the file hashes.
- Using the first union duration as the lower limit, or the first gap for an empty union, selected 83 of 123 intervals across 38 lanes. Checked 43 pages including empty pages. The 600 to 3,600 second range retained 12 of 19 CIO gaps. Original gap 10 appeared on page one. Offline Rust/WASM browser replay on Windows covered 320, 390, 1,050 and 1,280 pixel widths and both themes. The clipped and full-day Europe JSON downloads matched their respective P2ay SHA-256 values.
- Cancellation and recovery covered client state and rejection paths only. No live network fault injection. Existing site, predicted EOP, interpolation and event completeness limits remain. Lean checked scoped propositions including `Stkcraft.duration_selection`. Full refinement is outstanding for 44 registered algorithms. Numerical comparison with STK remains unverified.

## P2bi implementation plan · Select the first or last intervals in chronological order

1. Review interval list capabilities in [STK Time Tool](https://help.agi.com/stk/content/stk/timeTool.htm). Define per-lane ordering, count limits, empty lanes, ties and interaction with duration bounds. Distinguish local composition choices from documented behavior.
2. Verify order preservation, original ordinals, count bounds and partition invariance before integrating bounded Rust and read-only MCP calls. Preserve the response and digest when the new parameters are omitted.
3. Independently replay leading and trailing selections, excess counts, empty lanes, repeated sources and hidden tracks against pinned ISS archives before connecting UI controls.

### P2bi acceptance record

- The public [STK Time Tool](https://help.agi.com/stk/content/stk/timeTool.htm) lists first and last counts and duration bounds. STKCraft applies inclusive TAI nanosecond bounds first, then selects independently on each solved lane. Touching source intervals remain separate, tail rows stay chronological, oversized counts return all matches and empty lanes remain present. Counts are mutually exclusive. Omission adds no index. Coverage and gaps always refer to the full original partition.
- Point `STKCRAFT_P2AY_DIR` to the five original replies and run `cargo test --locked -p stkcraft-compute-api --features access-evidence --test timeline_durations -- --include-ignored --nocapture`. Subtract the original TAI endpoints independently and count eligible rows before or after each candidate. Two directions, four counts and six bounds combinations gave 240 queries and 1,824 comparisons across 38 lanes. There were 936 empty selections and 226 selections whose first retained ordinal exceeded one. Some bounds coincide on small samples. Checks included hidden sources, different constraints on the same pair, empty unions and invalid indexes with recomputed digests.
- A separate Cargo client ran the first interval, the last two with a 1 ns minimum, the last six with a 600 s minimum and the first 20,001 on each input. The Rust engine and read-only stdio MCP agreed on the structure and bytes of all 20 replies. Removing the indexes recovered the original bytes. Conflicting counts gave JSON-RPC error `-32602`. Project digests were unchanged. Repeated archive tests with `serde_json/preserve_order`. Linux ARMv7 and x86-64 were cross-checked at compile time only.
- Pinned Lean and mathlib4 checked `Stkcraft.ordinal_selection` for order, count and decomposition of eligible duration and `Stkcraft.ordinal_partition` for duration accounting given a valid partition. Both take the reported intervals as inputs. Approximate stations, predicted Earth orientation, explicit interpolation and event completeness limitations remain. All 44 registered algorithms still lack full refinement proofs. Numerical agreement with STK is unmeasured.
- Ran `cargo xtask lean --timeline` on one compact reply per input with independently retained SHA-256 digests. Used the first interval for the clipped case, last six with a 600 s minimum for both the unanchored and CIO cases, first 20,001 for the gap-only case and last two with a 1 ns minimum for the full European day. Eligible counts, original ordinals and selected duration sums passed on all 38 lanes. All five instance declarations had empty axiom lists.

## P2bj implementation plan · First and last intervals on native timeline layers

1. Review native lane filtering, navigation, reset, clipping and export. Establish the expected nonconsecutive original ordinals after a duration filter using actual ISS intervals.
2. Reuse Rust `DurationFilter` and `IntervalLimit`. Integrate first and last counts with existing SVG, tooltip, keyboard and theme conventions. Preserve layers, original row numbers, cursor attribution, the complete partition and original exports.
3. Compare each lane with P2bi Rust/MCP outputs. Check empty lanes, hidden sources, lane switching, reset and oversized counts. Inspect narrow and wide screenshots in both themes before P2bk web integration.

### P2bj acceptance record

- Fixed the expected rows from P2bi `cio-2.json` before implementation. The previous UI could not express the last six intervals lasting at least 600 s. The same `DurationFilter` and `IntervalLimit` now drive drawing, hit testing, seeking and marking. Union ordinals were 9, 11, 12, 13, 14 and 16. Gap ordinals were 12, 13, 15, 16, 18 and 19. A clip mark on union row 10 was rejected and the next edge reached the start of row 11. Full CSV bytes were unchanged.
- Keep original ISS replies and projects in `STKCRAFT_P2AW_DIR`, set `STKCRAFT_P2BI_DIR` to the 20 checked compact Rust/MCP results and configure `STKCRAFT_ISS_CIO_PROJECT`, `STKCRAFT_CIO_DIR` and `STKCRAFT_IERS_A`. Ran `cargo test --locked -p stkcraft-ui-egui --lib timeline_tests::bounds -- --include-ignored --nocapture` with 15 passes. Pinned each SHA-256 and compared counts, original ordinals, displayed durations and pages. Five inputs and four queries yielded 152 lane checks and 162 pages including empty ones. There were 59 empty selections. Across repeated queries 239 of 492 row visits were retained.
- Checked hidden lanes, repeated endpoints with distinct constraints, reset, switching, recomputation, discarded edits, oversized pastes and direction changes between pointer press and release. The old table clipped the UTC stop at 320 points. Verified endpoint glyphs and seek targets at widths of 320, 384, 576, 632, 680 and 1080 points after the fix. Inspected seven widths, two themes and Chinese, English and German offscreen on Windows Vulkan. WASM was compile-checked only.
- Rechecked all 20 replies in three batches with the pinned `cargo xtask lean --timeline` verifier. Every instance had an empty axiom list. Statements cover reported integer intervals and first or last selections. Interaction tests check the UI. Approximate ILRS sites, IERS predictions, the ISS interpolation choice and event completeness limitations remain. Full algorithm refinement and numerical comparison with STK are outstanding.

## P2bk implementation plan · First and last intervals on web timeline layers

1. Check how Rust/WASM handles original replies, duration-only replies and declared ordinal indexes. Reproduce the existing rejection path using pinned P2bi captures. Distinguish local display criteria from backend request identity.
2. Reuse the Rust selector, native key bindings and SVG controls. Preserve original numbers, provenance, ordering and complete downloads. Check the index against the request before display. Stale results, mismatched directions or counts and invalid digests must never replace a valid result.
3. Compare empty lanes, hidden sources, composed filters, paging, cancellation, reconnect and download digests with the checked Rust/MCP and native results. Check responsive layouts, both themes and keyboard interaction in a browser and state the limits of offline replay.

### P2bk acceptance record

- A pinned CIO reply reproduced rejection of a valid ordinal index. The ordinary compute action remains available alongside an explicit indexed run. Check the request, snapshot, complete sources and transitions before reconstructing an index. Rehashing changed row numbers cannot replace a valid result. Count errors mark only N.
- Checked the first 1, last 2 after a 1 ns minimum, last 6 after a 600 s minimum and first 20001 for five ISS configurations. An independent Rust consumer used the actual command schema and compared computed bytes with read-only MCP and all 20 P2bi captures. Project digests were unchanged. The web Rust model matched the P2bj native records over 152 lane checks and 162 pages, including 59 empty selections. The 239 retained out of 492 interval visits count repeated use across queries.
- In-process service tests cancelled an indexed Europe job and started a separate job. Recovery after discarding the acceptance and first result rejected a changed end or count and returned the archived bytes. Local browser replay used four WASM inputs and checked both themes, layouts from 320 to 1440 pixels, keyboard controls and original ordinals. Three consecutive downloads matched the respective archives and filename digests. Live browser HTTPS/WSS integration remains untested.
- Pinned Lean 4.7.0 and mathlib4 checked 20 instances of reported integer intervals, eligible counts, original numbers and selected totals with empty instance axiom lists. Browser behavior, physical accuracy, event completeness and full Rust refinement remain outside that proof. The ISS interpolation choice, approximate ILRS coordinates and IERS A predictions still apply. No STK numerical measurement was made.

## P2bl implementation plan · Mathematical constraints on merging across short gaps

1. Review gap merging in [STK Time Tool](https://help.agi.com/stk/content/stk/timeTool.htm). Separate published behavior from proposed equality, zero gap and composition rules. Define eligible intervals before designing the interface.
2. Work in integer TAI nanoseconds. Preserve original ordinals, actual selected time and bridged gaps separately. Prove ordinal conservation, ordered groups and span decomposition. Exclude bridged time from actual coverage.
3. Measure gaps from pinned ISS captures. Check thresholds below, at and above measured gaps, successive merges and empty lanes. Require independent Rust replay and Lean instance checks before planning MCP and both frontends.

### P2bl acceptance record

- Derived two boundary retention directions from the public [STK Time Tool](https://help.agi.com/stk/content/stk/timeTool.htm) and [Connect TimeTool Interval List](https://help.agi.com/stk/SubSystems/connectCmds/Content/cmd_TimeToolIntervalList.htm) features. STKCraft retains equality. It applies inclusive duration limits, then the ordinal cut, then grouping. Missing ordinals force a cut. Empty lanes give no groups. The original partition is unchanged.
- Verified independent digests for five P2ay ISS responses. The 38 lanes contain 96 adjacent boundaries. Deduplicated per-lane thresholds at each observed gap, one nanosecond below and above, zero and the unsigned maximum. Both directions with three filter combinations gave 2,184 cases including 252 empty results and 533 with a group of at least three rows. Separate program boundary tests cover touching endpoints, integer limits and malformed inputs.
- The first two Europe union rows have a gap of 5,143,532,409,668 ns. Both directions retain equality. A one-nanosecond threshold change in the respective direction permits joining. The last six CIO union rows meeting a 600 s minimum retain groups 9, 11 through 14 and 16 even at the maximum short-gap threshold. Selected time is 3,838,234,252,930 ns. Neither removed rows nor their surrounding boundaries count towards bridged time.
- An independent Rust consumer subtracted the epoch from absolute source TAI events and read original derived endpoints. It rebuilt groups for five complete and two indexed responses at the Europe boundary and one nanosecond either side, in both directions. Six runs of 53 lanes yielded 318 comparisons. Pinned Lean 4.7.0 and mathlib4 checked the general grouping theorem and these 42 instances. Each instance has an empty axiom list. Repeated use of the same intervals gives no physical accuracy estimate.
- Event completeness and full Rust refinement remain unverified. The strict check reports 44 registered algorithms without full refinement proofs. The ISS OEM omits interpolation metadata. Replay retains the explicit cubic Hermite choice. ILRS coordinates are approximate and IERS A includes predictions. STK numerical agreement remains unmeasured.

## P2bm implementation plan · Per-lane grouping index for Rust and read-only MCP

1. Design an optional retention direction and nanosecond threshold in the command shared by `timeline.compute` and read-only MCP. Pin the existing response bytes and filter behavior when omitted. Test conflicting parameters, noncanonical values and budget limits.
2. Build the index from complete lanes and checked selection conditions. Bind the source set, filter order, threshold, original ordinals, individual gaps and separate totals in the digest. Rebuild from an independent request and original lanes on replay. Reject self-rehashed edits, missing lanes, reversed rules and stale results.
3. Compare read-only MCP bytes with an independent Rust consumer. Repeat P2bl boundaries and empty lanes and check indexed responses with Lean. Then plan native and web layers that distinguish original coverage from time bridged inside a group.

### P2bm acceptance record

- Added mutually exclusive `keepGapsAtLeastNs` and `keepGapsAtMostNs` arguments to `timeline.compute`. Parse integer TAI nanoseconds and retain equality. Reject noncanonical values, conflicts and overflow. The new index binds sources, the optional coincidence query, parent selection digests, filter order, original ordinals, internal gaps and separate totals. Read-only knowledge pack 102 exposes command arguments, the Rust replay function and proof scope.
- Before and after the change, 20 existing ordinal responses across five ISS configurations matched their pinned archives byte for byte. Also checked five unfiltered replies after the change. Project bytes remained unchanged. An independent Cargo consumer and read-only MCP checked 44 grouped responses. Five full and two ordinal archives each covered both directions at the first Europe boundary and one nanosecond either side. A duration-only archive also covered zero and the unsigned maximum. A total of 334 lane checks included 92 empty selections and 962 rows in 621 groups. The same inputs recur across settings.
- Rebuilt the index from the original lanes and checked the request, source set and result digest. Rehashing altered members, endpoints, gaps, sources or claims did not bypass validation. Also tested order-preserving JSON. Read-only MCP tasks agreed with local Rust computation. In-process recovery rejected a missing condition, a reversal, a changed threshold and an altered parent cut. The recovered bytes matched the archive. Web rejects unsolicited groups. No public network integration was measured.
- Pinned Lean 4.7.0 and mathlib4 checked per-file claims linked to the grouping indexes. The propositions cover reported integer intervals only. Explicit cubic Hermite interpolation, approximate ILRS coordinates and IERS A predictions remain limitations. The strict gate still reports 44 registered algorithms without full refinement proofs. Numerical agreement with STK remains unmeasured.

## P2bn implementation plan · Grouped gaps on native timeline layers

1. Use P2bm archives to check source, union, intersection, gap and coincidence lanes. Preserve navigation between complete lanes, selected rows, groups and original ordinals. Cover equality, omitted middle rows, hidden sources and empty selections.
2. Extend the duration and ordinal panel. Use SVG icons, hover hints and keyboard direction controls. Convert entered seconds exactly to nanoseconds. Distinguish internal gaps from selected runs and show separate totals. Invalid input, cancellation and view changes must leave valid results intact.
3. Compare groups against Rust and MCP on real archives. Check pagination, narrow screens, light and dark themes and keyboard controls. Retain reviewable renders. After native verification, apply the same rules to the web client and backend recovery.

### P2bn acceptance record

- The native filter uses the public Rust gap rule. Alt+PageUp retains longer gaps, Alt+PageDown retains shorter gaps and both retain equality. Seconds parse to integer nanoseconds. Group badges seek the first original member even from another page. Dashed connectors have no interval of their own. CSV, evidence, marking and transport retain the complete solve or its real members.
- Replayed the 44 P2bm replies against the original P2aw inputs. The SHA-256 of the ordered filenames followed individually by the binary reply digests is `5c246570614b1c0e84e75b5ac678816218f7bb7ecad3aacbeb24ba6412ff4519`. Checked 334 lane cases, 92 empty selections, 621 groups, 962 member occurrences and 394 pages including empty pages. These counts reuse the same input data. Checked hidden sources, cancellation, overlong paste rejection, changes during a press and returning to a group's first page with the playhead already on its first member. Captured seven native Vulkan renders at widths from 320 to 1472 pixels in two themes.
- Reran Lean 4.7.0 with the pinned mathlib4 for Europe at 5,143,532,409,668 ns and ±1 ns with the lower bound on retained gaps. The union has two groups at equality and one at +1 ns. The seven members sum to 4,748,109,741,210 ns in all three cases. The proof concerns reported integer intervals. It does not establish GUI behavior, Rust refinement or physical accuracy. Cubic Hermite interpolation, approximate ILRS sites and IERS A predictions remain limitations. No STK oracle measurements are available.

## P2bo implementation plan · Web grouping and backend recovery

1. Replay the same P2bm files in the Rust web client. Check the original source set, requested direction and threshold, duration and ordinal parents and each lane before accepting a grouped response. Reject unsolicited, missing or inconsistent indexes.
2. Extend the existing web filter. Share the native input, SVG, group and original-member semantics. Keep local edits separate from explicit requests for a server index. Preserve downloaded bytes, evidence and real member navigation.
3. Check reconnect, duplicate and stale replies, cancellation, page changes, narrow screens and both themes on the same ISS data. Compare the Rust, MCP and web results and their scoped evidence. Report any transport paths that were not measured.

### P2bo acceptance

- Web reuses the [Rust grouping rule](../../runtime-and-data-services.md). Rebuild duration, ordinal and grouping indexes before accepting a result. Check the job, sources, rule, threshold, members, gaps and evidence identity. Rehashed changes, stale jobs and reversed directions cannot replace accepted data. Connectors supply no events. Original members and group starts have separate targets. Local filters leave downloads intact.
- With the P2bk web inputs and `STKCRAFT_P2BM_DIR` set to the P2bm replies, `cargo test --locked -p stkcraft-web --lib -- --include-ignored --nocapture --test-threads=1` passed 19 tests. Replayed the same 44 files and collection digest as P2bn across 334 lane cases, 92 empty selections, 621 groups, 962 members and 394 pages including empty pages. The counts reuse the same physical inputs.
- In a Windows browser, an independent Rust/WASM entry loaded the application modules for offline clip, first, Europe and CIO replay. Checked both themes, widths from 320 through 950 pixels and desktop, exact seconds, invalid input recovery, keyboard focus and cross-page jumps. Fixed wrapping of the clear icon and incorrect HTTPS status during offline replay. Browser downloads for CIO (54,424 bytes) and Europe (66,211 bytes) matched `cio-2-0.json` and `europe-2.json` respectively.
- Ran `cargo test --locked -p stkcraft-server grouped_iss_recovery -- --ignored` for retained jobs, conflicts, replacement and cancellation in the Europe project. With the P2ae disposable certificate setup, pinned CIO project, EOP and CIO tables and the same archive, `cargo test --locked -p stkcraft-server --test https -- --include-ignored --nocapture --test-threads=1` passed both tests. The Rust client reconnected over loopback. The CIO stream resumed after sequences 250 and 499 and delivered 715 consecutive notices in this run. Identical retries reused the job and a 1 ns change failed. The compact HTTPS result matched the browser file. Sequence counts depend on scheduling. Live browser authentication and public networks remain untested.
- Reran `cargo xtask lean --groups at-least` on both downloads using the independent P2bm digests and 5,143,532,409,668 ns and 5,143,532,409,669 ns respectively. Both instance axiom lists were empty under Lean 4.7.0 and the pinned mathlib4. This covers reported integer intervals and groups. ISS uses explicit cubic Hermite interpolation, ILRS sites are approximate and IERS A includes predictions. Event completeness, physical accuracy and numerical agreement with STK remain unverified.

## P2bp implementation plan · Two-lane difference and symmetric difference

1. Check the two-list merge operations in the [STK Time Tool](https://help.agi.com/stk/content/stk/timeTool.htm). Define A minus B and symmetric difference on two directed sources from one complete transition partition. Specify the common domain, touching endpoints, empty results, distinct constraints on the same pair and stale sources. Exclude internal display gaps.
2. Reuse checked integer TAI boundaries in the Rust library. Write independent membership checks and Lean 4 and mathlib4 proofs before adding the read-only command option, knowledge entries and MCP support. Bind ordered sources and the request. Preserve results when the option is absent.
3. Replay pinned ISS projects, reverse the operands and check membership, time and original evidence per interval. Verify that the union of both differences equals the symmetric difference before adding native and web controls.

### P2bp acceptance

- Used the public two-list Minus and XOR definitions in the [STK Time Tool](https://help.agi.com/stk/content/stk/timeTool.htm) on complete sources with a common TAI epoch and half-open intervals. Both directions and XOR share one response. Inspect canonical sources first, pin the set digest and ordered positions and retain all transitions. See the [command and Rust interface](../../runtime-and-data-services.md) and [proof scope](../../formal-methods.md).
- Used the P2ay clip, plain, first, europe and cio captures in that order, then ascending left and right positions excluding identical positions. All 17 tests passed with `cargo test --locked -p stkcraft-compute-api --features access-evidence --test timeline_durations -- --include-ignored --nocapture --test-threads=1`. An independent check subtracted the epoch from source event instants, split at every endpoint and tested inclusion per span. It checked windows, totals and change positions. Three difference tests passed in an external Cargo project with JSON order preservation.
- Reused P2bm ISS projects, IERS A and CIO tables. An independent Cargo project called the public library and repeated each request over read-only MCP. Five original responses were byte-identical. Saved 54 compact results without the protocol envelope as `<configuration>-<left>-<right>.json`. Concatenating filenames and binary response SHA-256 values in the order above gives digest `f854452b6b518cf0dea01f4dcba37c8e8a222a9e9eb54a2d70a4cb66ff1eba49`. Eight pairs had the same endpoints with different constraints and 24 included hidden sources. Each direction produced 120 windows and XOR produced 240. Empty counts were 31, 31 and 24. These counts reuse the same inputs.
- Set `STKCRAFT_P2AY_DIR`, `STKCRAFT_P2AZ_DIR`, `STKCRAFT_P2BM_DIR` and `STKCRAFT_P2BP_DIR` to the matching archives and retain the independent digests and daily table. The engine test `real_source_difference` checked simultaneous duration, ordinal and gap options and rejected invalid requests. Also tested missing fields, swapped operands, stale digests and rehashed boundary and evidence changes. State and source files remained unchanged.
- Seven batches of `cargo xtask lean --timeline` checked 54 files with empty instance axiom lists. Europe sources 1 and 2 yielded directional totals 564,651,489,258 and 757,211,608,887 ns and XOR 1,321,863,098,145 ns. No exact handoff occurred in the observed inputs. A separate universal theorem checks its semantics. The ISS OEM uses explicit cubic Hermite interpolation, ILRS sites are approximate and IERS A includes predictions. STK agreement and full Rust refinement remain unverified.

## P2bq implementation plan · Native timeline source comparison

1. Select ordered sources in the native layered timeline and check endpoints, contexts and set digest. Keep selection independent of display order and visibility. Clear comparisons on solve invalidation so stale positions cannot carry over.
2. Reuse the Rust results for left minus right, right minus left and XOR layers. Use SVG actions, hover details and keyboard controls. Link each window to original changes, distinguish exclusive time and preserve complete coverage and export semantics.
3. Replay all 54 results and check reversal, distinct constraints on the same endpoints, empty and hidden lanes, page changes, narrow screens and both themes. Follow native verification with Web and backend recovery integration.

### P2bq acceptance

- D opens two lanes with canonical sources #1 and #2 as A and B. Alt+A and Alt+B skip the other binding. Shift+D swaps them. Swatch numbers are independent. Endpoint and solve digest must match uniquely. Pin changes, revisions and new results clear the binding. Stale gestures are dropped. See [native controls](../../runtime-and-data-services.md).
- Reused the P2aw projects, ISS CIO project, IERS A, CIO series and P2bp files pinned above. Ran `cargo test --locked -p stkcraft-ui-egui --lib native_pair -- --include-ignored --test-threads=1 --nocapture`. Five tests passed. Checked 54 ordered pairs, 162 lane cases, 480 windows, 86 empty lanes and 204 pages including empty ones. These include 24 pairs with hidden sources and eight with the same endpoints under different constraints. Checked each boundary and source event, reversal, page jumps, marked ranges, filtering and complete combined CSV. Three grouping and 17 duration API tests also passed.
- Checked control bounds and overlap at 320, 384, 480, 520, 640, 800, 916, 1152 and 1472 points. Inspected seven Windows Vulkan offscreen renders covering Chinese, English, German, both themes, narrow widths, empty results and source details. The existing VI mark and theme remain in use with new tintable SVG controls.
- P2bp input limitations still apply. Pages, directions and repeated solves measure software coverage only. Continuous event detection, full Rust refinement and STK numerical agreement remain unverified.

## P2br implementation plan · Web pair comparison and recovery

1. Use the same canonical sources and digests in Web and project the pinned original response via the public Rust API. Check order and distinct constraints on shared endpoints. View changes require no solve. Invalidate stale selections.
2. Retain original arguments and source digest across backend requests, reconnects and downloads. Verify declared differences against the original request. Reject omission, reversal, changed contexts and rehashed tampering without resubmission.
3. Compare native and Web projections per interval and page using the same 54 responses. Exercise keyboard access, hidden tracks, both themes, narrow layouts and window evidence. Report offline recovery separately from live interoperability.

### P2br acceptance

- Web projects pinned replies through the public Rust API. Reproduced acceptance of an unsolicited comparison and loss of solo on swap. After fixing both, checked canonical order, distinct constraints on shared endpoints, reordering, hiding, solo, field shortcuts, invalidation, omissions and rehashed tampering. Older reports without transitions still bind sources by content.
- Used five P2ay originals, 54 P2bp replies and the P2bq native record. Each frontend checked changes, integer durations, windows and pages against the same archives. Compared lane records across both. The 162 lane cases contained 480 windows, 86 empty results and 204 pages including empty ones. There were 24 pairs with a hidden source and 8 pairs with different constraints on shared endpoints. Seven batches of `cargo xtask lean --timeline` reproduced all 54 P2bp integer instances with empty axiom lists.
- An independent Cargo consumer and read-only MCP used the P2az Europe project and the same IERS A table. Selected sources 1 and 2 with the P2bm filters `minimumDurationNs="1"`, `lastIntervals=2` and `keepGapsAtLeastNs="5143532409668"`. Both returned 71,040 bytes of compact JSON with SHA-256 `80090240266618a0102fb99bfc1a2e2d77ab2440a364461469835d0547ff88cc`. The comparison matched the P2bp Europe 1 and 2 result. Removing that field reproduced P2bm `europe-1-0.json` byte for byte. Store this reply as `STKCRAFT_P2BR_DIR/europe-joined.json`. With the P2bo environment and `STKCRAFT_P2BP_DIR`, all 24 tests passed under `cargo test --locked -p stkcraft-web --lib -- --include-ignored --nocapture --test-threads=1`.
- Checked the combined reply separately with `cargo xtask lean --groups at-least 5143532409668 <file> <sha256>`. The threshold must match the request. Plain `--timeline` rejects a grouped archive. This check is separate from the 54 pair replies. Regenerated the bilingual documentation index with `cargo xtask knowledge --write` for knowledge version 104.
- Chrome replayed real archives offline. The harness provided session framing and input events. Checked seven views at 320, 390, 580, 961, 1170 and 1344 CSS pixels, both themes and window evidence. After swapping, the Europe and CIO downloads matched the original 62,800 and 50,770 bytes. Two server recovery tests exercised cancellation, stale tickets and changed parameters.
- Three HTTPS/WSS loopback tests used disposable certificates. A Rust client disconnected, verified the retained ticket on reconnect, received a conflict on reversing the same request ID and retrieved CIO bytes identical to the archive. Browser mutual TLS reconnect, cross-host deployment and persistence across restart remain unverified.
- Repeated queries share the interpolation, station and IERS prediction limitations of P2bp and add no independent observations. Event completeness, physical accuracy, full Rust refinement and numerical agreement with STK remain unverified.

## P2bs implementation plan · Fixed time offset

1. Check Fixed Time Offset in the [STK Time Tool](https://help.agi.com/stk/content/stk/timeTool.htm) and the public Connect description. Define source, direction, units, domain and out-of-bounds behavior. Distinguish published semantics from local boundary conventions. Shifted windows are for scheduling only and confer no new visibility evidence.
2. Start from complete source windows bound to a digest. Check translation, order and duration invariants in signed TAI nanoseconds. Retain original numbers, unclipped endpoints and clipping reasons. Verify interval relations in Lean/mathlib4 before integrating the public Rust API, command, read-only MCP, knowledge pack and Skill.
3. Compare the same ISS archives with an independent Rust calculation. Exercise zero, positive and negative shifts, complete exclusion, exact boundaries and overflow rejection. Record inputs and proof scope. Check native, Web and recovery separately.

### P2bs acceptance record

- See [runtime and data services](../../runtime-and-data-services.md#fixed-time-offsets-for-scheduling) for public semantics and local conventions. Checked Lean/mathlib4 theorem `Stkcraft.fixed_time_offset` before connecting Rust, read-only MCP, knowledge and Skill. The integer model covers duration before clipping, inverse membership, order, non-overlap after clipping, exclusion, the duration bound and zero identity. Separate digests bind the Rust source and proposition.
- Reused the P2ay clip, plain, first, europe and cio ISS replies and P2bp projects. The NASA OEM omits interpolation, so these runs use cubic Hermite. ILRS positions are approximate and IERS A includes predictions. A CIO copy without the external OEM stopped the solve. The successful run used the project matching the P2bp digest with the original OEM available. Repeated offsets add no observations.
- Tested five shifts on each of 19 canonical sources. For nonempty inputs use zero, either extreme 1 ns outside the domain and exact contact on either side. For empty inputs use zero, ±1 ns and ±domain width. All 95 Rust and MCP replies matched byte for byte. Of 260 window instances, 52 fell before and 52 after the domain, 15 clipped at each end and 126 stayed intact, retaining 156. Also advanced Europe source 2 by 1 ns with paired comparison, duration, last selection and grouping. Removing the schedule restored the exact parent replies.
- Order archives by the views above, source number and case number. Concatenating each UTF-8 filename and raw file SHA-256 gives batch SHA-256 `0c554e5f150c81f8be67d00684c316dca26b9a7ef25f84a047f153b915ef4995`. See `crates/compute-api/tests/timeline_durations/offset.rs`. Independent Rust checks partitioned original events against the inverse domain in 379 cases including exact contact and 1 ns residuals. Separate cases checked overflow rejection and tampering.
- Checked 95 replies in batches with `cargo xtask lean --timeline <file> <sha256>` and the combined reply with `cargo xtask lean --groups at-least 5143532409668 <file> b337820608c96fb3b6a3ad516e00bc4d97340be9b80009bd4403367845a41a37`. All 96 instances checked ordinals, translated endpoints, clipping or exclusion, retained count and total. A local mutual TLS HTTPS/WSS reconnect recovered the 48979-byte CIO archive with SHA-256 `6f5dea4df98c2ec5fdc8dd4b70fd7d41419b82de4129dcf06df0eed652b38fb2`. Changed source, sign or digest cannot reuse the old request.
- Schedules imply no visibility. Continuous event completeness, physical accuracy, whole-algorithm Rust refinement and STK numerical agreement remain unverified. Native and Web controls have separate acceptance steps. The current Web client rejects schedules it cannot display.

## P2bt implementation plan · Native timeline schedules

1. Derive read-only schedules from verified complete lanes using the public Rust API. Bind source number, digest and signed offset. Invalidate stale projections after changing views or solving again.
2. Share a ruler across source and schedule lanes and distinguish schedules from access. Use VI and SVG controls for signed offset, clipping, exclusion and navigation to original boundaries. Preserve original statistics and exports.
3. Check windows, empty sources, negative offsets, extreme inputs, keyboard use and narrow and wide layouts against P2bs captures. Follow with P2bu Web submission, reconnect and original downloads.

### P2bt acceptance record

- The native timeline derives an outlined lane from the complete stamped solves using the public Rust operation. It shares the ruler and scene clock. Original edges remain accessible even for an excluded row. See [native controls](../../runtime-and-data-services.md#native-timeline-schedules).
- `cargo test -p stkcraft-ui-egui --lib schedule -- --include-ignored` requires the original P2aw projects, IERS A, CIO inputs and the P2bs archives. The tests check the aggregate digest above before replaying 95 responses, including 20 from empty sources. For 260 occurrences they checked all 520 original endpoints, 156 retained starts and 104 rejected seeks. These are repeat queries on the same data.
- Confirmed signed input, overflow rejection, previous-result retention, stale pointer release, revision changes, track removal, keyboard and mouse actions, filter and order independence, unchanged access CSV and DEBUG redaction. Checked seven control positions at ten widths from 320 to 1472 points. Inspected seven WGPU renders, including the shared 3D view, narrow panels, an empty source, exclusions and paired differences. Replayed 54 ordered pairs with 162 lanes and 480 windows.
- Reran `cargo xtask lean --timeline` on the seven displayed inputs (`europe-1-1`, `cio-1-1`, `europe-2-1`, `first-1-1`, `europe-2-2`, `clip-1-1`, `europe-1-3`) and `plain-2-4` from P2bs. Lean 4.7.0 and the pinned mathlib4 checked the reported integer schedules. The scope excludes GUI correctness, the full Rust implementation, continuous visibility and STK numerical agreement. The input assumptions in P2bs still apply.

## P2bu implementation plan · Web timeline schedules

1. Bind the requested canonical source, source-set digest and signed TAI offset in the Web Rust client. Validate replies against original bytes and transitions. Reject stale, altered or unsolicited schedules.
2. Add read-only outlined clips to the existing Earth workspace and its shared clock. Support original-edge and retained-start navigation, excluded rows, keyboard controls and responsive layouts. Preserve access results and exports.
3. Replay the pinned P2bs cases. Verify submission, cancellation, reconnect and byte-identical original downloads. Separate browser observations from transport and mathematical evidence.

### P2bu acceptance record

- [Web timeline](../../runtime-and-data-services.md#web-timeline-schedules) binds the canonical source, signed offset, optional pair and filter selectors to the original request. The Earth view, clips and navigation use one clock. The inspector submits the applied selection. A local change does not change the accepted download.
- `cargo test -p stkcraft-web --lib -- --include-ignored` passed 30 tests with the reference archives. Replayed all 95 P2bs responses, including 20 from empty sources. Checked 520 original endpoints, 156 retained starts and 104 exclusions. Compared both original solver minutes and rounded TAI nanoseconds. Tests rejected mismatched signs, sources, filters, proof metadata, stale jobs and modified rows.
- An independent Rust/WASM browser replay used the Europe and CIO archives and matching ECEF states. Inspected the layout in headless Chrome. Checked the globe, shared cursor, keyboard, offset input and toolbar at widths 320, 390, 580, 768, 820, 991, 1024, 1280, 1366 and 1440 CSS pixels. At 320 the Fit control initially wrapped. It now shares the row with Schedule. Verified the downloaded bytes in Rust against `europe-1-1.json` (60776 bytes, SHA-256 `c8bfa6e9223b6c001078956cf57a0b0f9b22698fafaaeb758ce9c7aab9f4d35c`) and `cio-1-1.json` (48979 bytes, P2bs digest).
- Ran `cargo test -p stkcraft-server --test https fixed_offset -- --include-ignored --test-threads=1` with temporary mutual TLS certificates and the pinned CIO inputs. A Rust client resumed progress after reconnect, rejected a conflicting shift and obtained the original HTTPS bytes. A separate cancelled job remained cancelled on reconnect and exposed no result. No live browser login or production deployment was tested.
- The P2bs proof scope and input limitations still apply. The two clients share the integer calculation. Rendering and the display clock use floating minutes. The repeated runs measure consistency, not new observations or an independent STK comparison.

## P2bv implementation plan · Shared Rust schedule rows

1. Keep the time offset algorithm and response format stable. Move validation of original edge references, row identities and clipping states from the two displays into a typed Rust projection for external consumers.
2. Replay the digest-bound inputs with an independent Rust caller. Check exact integer edges and original solver minutes separately. Reject stale sources, incomplete results and duplicate identities.
3. Reuse the projection in native and WASM views. Repeat the UI, MCP, transport and formal evidence checks before accepting the migration.

### P2bv acceptance record

- [Typed schedule rows](../../runtime-and-data-services.md#typed-rust-schedule-rows) now carry change numbers, solver minutes, integer ticks, unclipped bounds and retention. Live solves and archived responses use the same Rust binding. Display order may change. A missing, repeated or stale context or a different window count invalidates the binding, including on a hidden track.
- Run `cargo test --locked -p stkcraft-compute-api --features access-evidence --lib --test timeline_durations -- --include-ignored` with the pinned archives. Six unit tests and 21 integration tests passed. The four offset tests also passed with an external caller enabling `serde_json/preserve_order`. Substitutions and truncations test rejection only.
- A separate Cargo project called the Rust engine and read-only stdio MCP. Recomputed all 95 P2bs replies and the Europe combined request. All matched the saved bytes and the project digest remained unchanged for each of the five inputs. The 95 cases replayed 260 window entries, 520 original endpoints, 156 retained spans and 104 exclusions. The five shifts per source repeat the same input. 450 endpoint conversions differed from their original minutes. ARMv7 and x86-64 Linux passed cross-target compilation of the compute API with `access-evidence`. These were compilation checks only.
- Across the five P2ay parents there were 52 source window entries. When converting the 104 original endpoints to integer nanoseconds and back, 90 returned a different floating-point minute. For example, the start of window 1 in source 2 of `clip` was 818.312370300293 min. Converting 49098742218018 ns back gave 818.3123703003 min. These values address the same tick. The ordinary test now checks the original minute bits in `clip-2-0`. The difference is a representation effect and gives no estimate of physical error.
- Repeated the P2bt and P2bu UI tests with the original inputs. Eight native schedule tests and 30 Web tests passed. The seven Vulkan frames and ten Chrome captures at 320–1440 CSS px matched their earlier PNG bytes. The downloaded Europe and CIO responses matched the original 60776 and 48979 bytes. Two loopback mutual TLS tests passed, including WSS resumption, HTTPS retrieval and cancellation.
- Repeated `cargo xtask lean --timeline` for the eight captures named in P2bt and `cargo xtask lean --groups at-least 5143532409668` for the pinned P2bs combined request. Lean 4.7.0 and mathlib4 `a45ae63747140c1b2cbad9d46f518015c047047a` checked the integer offset theorem and these nine instances. P2bs input and accuracy limits still apply. This does not certify the Rust implementation, UI or physical visibility. `cargo xtask parity` reports no STK measurements.

## P2bw implementation plan · Interval list span and extrema

1. Check the Span, Longest and Shortest components in the [STK 13.1 Time Tool](https://help.agi.com/stk/13.1.0/Content/stk/timeTool.htm). Preserve existing `longestNumber` behavior. Separate the interval from the first start to the last stop from accumulated coverage. Document empty lists, ties and one-based identifiers as explicit local conventions.
2. Start with the pinned source and derived series. Verify against original TAI endpoints, including gaps and empty lists. Record missing evidence for ties where the input has none. Do not introduce synthetic observations.
3. Check the integer model in Lean and mathlib4, the Rust implementation and independent replay separately before exposing new results through the command, MCP and displays.

An initial inventory of the five P2ay parents found 38 source and derived lists. Eleven were empty and 14 had a single interval. The remaining 13 spanned more than their covered duration. No multi-interval list had a tied minimum or maximum. Replays do not add independent observations.

### P2bw acceptance record

- Reviewed interval selection in the [STK 13.1 Time Tool](https://help.agi.com/stk/13.1.0/Content/stk/timeTool.htm). The Rust function `IntervalSummary::from_intervals` checks positive ordered intervals and uses integer TAI nanoseconds. Subtracting total duration from the span gives the sum of internal gaps. The earliest one-based row wins a tie. Empty lists have no span or extrema. P2bs input limits still apply. The NASA ISS OEM lacked interpolation metadata, so the local calculation used cubic Hermite interpolation. ILRS locations are approximate and IERS A includes predictions.
- An independent Rust consumer rebuilt the source and derived lists from the P2ay split TAI endpoints. The 38 lists contained 123 rows including 52 source records. Europe `any` had seven intervals spanning 35310123596191 ns. They covered 4748109741210 ns and left 30562013854981 ns in internal gaps. Row 5 was longest at 778092041015 ns and row 7 was shortest at 434981689453 ns. The digits reflect integer representation. They do not measure event time accuracy.
- Added `includeIntervalExtrema=true` to each P2ay request and the combined P2bs `joined` request. Engine and read-only stdio MCP results matched. Removing the new index restored all six earlier byte streams exactly. Project digests remained unchanged. The table pins the new local responses. The repository does not distribute the archives.

| Reply | SHA-256 |
| --- | --- |
| clip | `9fb9064e37ef36f6ac2dd78d673af8396b8aebc33026d2f2ce243df7136ab78e` |
| plain | `1de51f1229bbaac12709ba9cb088fdc4fff785f55d0718512fa4be5438b8ca0b` |
| first | `31b5c7b900a5603d84f599c23ee7b03f828dae9b3e4c9e47550ba7ed7a834e30` |
| europe | `44c24069821a567e2df9434bdf90e08148b6357c0bf6a1a52437fd578a8103da` |
| joined | `5675ea835d0cbad49df336b85dd1fa9f66997055fda4b54d8a051ad77ef43e28` |
| cio | `7caa7df62c0e560aa37fa99148d614b06a014d17816e426cca298ce33ae9517b` |

- With Lean 4.7.0 and mathlib4 `a45ae63747140c1b2cbad9d46f518015c047047a`, ran `cargo xtask lean --extrema` for the five P2ay parents, `--timeline` for the first five entries above and `--groups at-least 5143532409668` for joined. Each input consists of a file and its independent digest. `Stkcraft.interval_extrema` proves the earliest optima and the span identity for nonempty lists of positive ordered nonoverlapping integer intervals. Concrete checks cover endpoints, totals, gaps and row numbers and have empty axiom lists. The general theorem has a separate axiom audit. Rust correspondence, event detection and numerical agreement with STK remain unverified.
- With the six JSON files in `STKCRAFT_P2BW_DIR` and the earlier inputs, `cargo test -p stkcraft-web --lib -- --include-ignored`, `cargo test -p stkcraft-ui-egui --lib timeline_tests::bounds::schedule -- --include-ignored` and `cargo test -p xtask proofs -- --include-ignored` passed 31, 7 and 20 tests respectively. Checked seven Vulkan layouts. Chrome verified the tooltip and accessible labels on Europe and CIO responses. All ten widths (320–1440 CSS pixels) retained the globe and timeline in one workspace. Both existing schedule downloads matched their original P2bs bytes.

## P2bx plan · Internal gap extrema

1. Review the longest and shortest gap choices in the Time Tool. Distinguish positive internal gaps, touching rows and the margins of the analysis domain. Document local conventions independently of the domain complement in `gaps`.
2. Reconstruct each adjacent pair from original P2ay endpoints. Bind the neighboring row numbers and check the sum against P2bw. Label cases with no archive evidence.
3. Verify the mathlib4 integer model, Rust checker and independent replay before exposing an opt-in query, MCP, Skill and both tooltip views.

The initial P2ay inventory found 96 adjacent pairs across 13 multi-row lists. All gaps were positive. An independent Rust replay matched every P2bw internal gap total. Europe `any` had its shortest gap between rows 5 and 6 (5032191467286 ns) and its longest between rows 1 and 2 (5143532409668 ns). The archives contain no touching rows or tied gap extrema.

### P2bx acceptance record

Five pinned P2ay replies contain 38 lists with 123 interval occurrences. Eleven lists are empty, fourteen have one row and thirteen contain 96 positive internal gaps. A separate Rust consumer reconstructed the pairs and totals from TAI endpoints. Engine and stdio MCP results matched byte for byte. The additional Europe result combines selection, grouping, difference and offset. These are the input pins for the replay tests under `STKCRAFT_P2BX_DIR`.

| File | SHA-256 |
|---|---|
| `clip.json` | `47751ea52dc4a2c45e69bb1d8fa4e0d9d5982f2dc8c1f8cf26942a795842dbd0` |
| `plain.json` | `da8ca5191e25d31723283558392583c94e74c4e81dc2a2b59f909c897026e409` |
| `first.json` | `cd482cd362bf175aa3a03dda181aa4d49aef7103808e521f0dd45a2a0a65950b` |
| `europe.json` | `6c2c9bcbeed93296f3b33069770fd88887625405aaa43c7acad5a07a54762373` |
| `joined.json` | `a744b27ac285f063c1d616d74101e04345ce060d47236c9a4336d38ecf087c0c` |
| `cio.json` | `affa2804b8be7236a08180f7dcd02c911e27ffa06f5c33b9786d3b55777af5fa` |

- Lean 4.7.0 and mathlib4 `a45ae63747140c1b2cbad9d46f518015c047047a` checked `Stkcraft.gap_extrema` on the five pinned parents with `cargo xtask lean --gap-extrema`, the five new results with `--timeline` and the combined result with `--groups at-least 5143532409668`. The evidence covers positive adjacent pairs, earliest extrema and the total of internal gaps.
- Both tooltips use complete rows. A filtered Web list of one row still reports six gaps for Europe’s union. Missing, unsolicited and altered indexes fail replay. The orbit and orientation limitations of P2ay still apply, including the local cubic Hermite interpolation choice and IERS A predictions. No Rust correspondence, physical precision, STK equivalence or observed tie cases are claimed.

### Full-surface workspace

1. Reproduced the square clipping and fixed dock. Kept the short-axis camera scale and tested projection at both edges beyond the former square.
2. Moved window state, commands and placement to `stkcraft_render::workspace::Layout`. Both hosts use full-surface rendering and independent windows. The desktop renderer uses egui. The existing read-only WASM adapter binds browser elements to the shared state.
3. Checked a 76-pixel timeline drag at 1072×990 in both hosts with pinned ISS data. Tested native scale changes, focus restoration and camera stability. Tested Web resizing, playback, window controls, keyboard movement and narrow screens. Vulkan snapshots are presentation checks only.

### Next integration work

Continue moving shared controls and presentation data into the common Rust workspace. Compare both hosts with the same authenticated project, command sequence, epoch, frame and viewport before claiming packaging-only differences. Preserve the remote read-only capability boundary until authenticated editing is implemented.

## P2by plan · Shared 3D navigation

1. Use the [public STK training](https://help.agi.com/stk/13.1.0/Content/training/L1_BuildScenarios.htm) as a reference for left rotation, right drag down to approach and up to recede, and restoring the initial view. Reproduce the right-button and portrait projection discrepancies first. Middle drag and input sensitivity are local choices.
2. Unify gestures, wheel units, camera limits, reset and short-axis framing in the Rust renderer. Hosts adapt native events. Keep window input separate from the scene and preserve authorization, clock and project state.
3. Compare projections with the same pinned ISS project, epoch, Earth-fixed axes, viewport and inputs. Retest rejected inputs, desktop events, browser interaction, small windows and timeline. Separate geometric checks, visual review and external comparisons.

### P2by acceptance record

- Before the change the portrait ray at the top left of 540×960 and the desktop right-drag approach both failed. `Camera3d::navigate` now consumes logical input. Both paths use short-axis projection in `Camera3d::view_at`. Menu, toolbar, canvas and title bar retain their respective input scopes.
- `shared_navigation_projects_pinned_iss_states_through_both_hosts` loads the P2aw Europe project and pinned IERS A. It compares 15 Web frame records, four objects, 960×540 and 540×960, and four checkpoints after rotation, zoom, pan and wheel motion. The 480 comparisons check TAI, units, Earth-fixed axes and EOP digest. The maximum difference between the Rust presentation paths was about 4.02×10⁻¹³ pixels in projection and 3.31×10⁻¹² km in Earth-fixed position. Earth orientation includes predictions.
- Also exercised desktop input, narrow wrapping, floating timeline drag and wheel isolation, rollback and bounded DEBUG records. All 33 Web tests including local archives passed. In Chromium at 1072×990 and 150% scale, an 80-point downward right drag, 100 points of upward wheel motion and one zoom-in click matched on a 660×570 clip. Comparing full screenshots after reverse drag found 42 pixels differing by one channel level in the corresponding physical region. Reviewed 1440×760, 320×640, 360×720 and Vulkan landscape and portrait snapshots.
- A separate Cargo project used the public Rust API and derived on-axis displacement from the Earth-fixed radius and similar triangles. At 576×960 and 960×576, 120 checks yielded a maximum difference of about 2.05×10⁻¹³ pixels. This tests API reuse and a projection identity.
- The public training informs interaction semantics only. No STK accuracy result or formal proof of camera code. Web CPU and native GPU lighting, marker and trajectory layers still differ. Next, derive objects, instants, coordinates and availability from the same authorized snapshot, keeping read and edit capabilities distinct.

## P2bz plan · Six independent modules and one assembly

1. Check upstream manifests, public interfaces, versions and licensing. Separate Rust libraries, independent services and build-time proofs. Keep authentication implementation private.
2. Add a reusable Rust composition library for time, ephemeris and geometry. Preserve the epoch, scales, frame, units and data identity. Reject invalid inputs and unverified data.
3. Surface integration states via knowledge.status and MCP, distinguishing linked libraries, external services, the proof index and pending review. Check pinned kernels, an independent Rust consumer, WASM compilation and workspace gates before integrating further modules in dependency order.

### P2bz acceptance record

- The [integration plan](../../module-assembly.md) tracks 18 deliverables. H1, H2, T1 and G1 switched. H3 used an independent Rust consumer. F1 passed the Lean 4.7.0 and pinned mathlib4 audit. UTC policy v1 has 28 pairs of big-endian i64 Unix seconds and i32 offsets with SHA-256 `e9fa2ab7b6645e15449b648ea89c2ded998af28d5ab236888d7c7c82ed1815b8`. Changing either field of any row must fail.
- The consumer checked naif0012.tls and de440s.bsp against `assets/naif/kernels.tsv`. It evaluated the existing LSK model at UTC midnight on 2000-01-01, the leap second on 2016-12-31 plus 789012345 ns, noon on 2026-12-18 and midnight on 2027-05-20 plus 1 ns. Comparing Spk and GeoCalc SpkKernel for target/center 301/399, 10/399 and 399/0 gave 12 geometric states. Maximum absolute component differences were 1.490116119e-8 km and 7.105427358e-15 km per TDB second. The spherical round trip differed by at most 2.980232239e-8 km per component.
- A common-data implementation comparison does not establish physical accuracy or STK parity. F1 covers the integral epoch contract only. Separate ET models, EOP, kernel evaluation, private authorization and services remain on the integration plan.

## P2ca plan · T2 UT1 interpolation

1. Freeze P2bz outputs across observations, predictions, polar motion and leap intervals. Pass only validated, consecutive UTC midnight samples to the time adapter.
2. Use the independent library's leap-aware interpolation. Keep polar motion, coverage and prediction policy in frames. Read all exact knots directly, including the final one.
3. Replay identical file bytes and epochs independently. Check range failures, prediction denial, final knot and leap seconds. Record numerical differences. ET models and derivatives have separate acceptance criteria.

### P2ca acceptance record

- Pinned IERS finals2000A Bulletin A SHA-256 `f7c0e9e5033b92ecd2488cf20cdf015c8aa2229f3153eceafd17d862b19fc961`. A Rust consumer compared all 20,030 intervals at their start, 1 ns later, midpoint and 1 ns before the end, plus the final knot separately. 25 intervals contain leap seconds. 1,487 of 80,120 samples use UT1 predictions. Both forecast policies were exercised.
- Compared with P2bz, 328 DUT1 values differed in binary64 with maximum absolute change 1.1102230246251565e-16 seconds. Both polar components remained bit-identical. The new path matches direct provider calls bit for bit. The host reads the last knot directly and prohibits extrapolation.
- Lean 4.7.0 with pinned mathlib4 verified the real-number offset interpolation identity `Stkcraft.module_dut1`. Floating-point rounding, IERS observations, Earth rotation and accuracy remain outside scope. T2 still includes ET inversion and derivatives.
- T2 follow-up. On the same 80,120 instants with pinned naif0012.tls, time 0.2.9 `TimeContext::to_et` differed from the host LSK iteration once and `convert::tai_to_et` differed 21 times. Maximum absolute differences were 2.842170943040401e-14 s and 2.9802322387695313e-8 s respectively. Inverting the same host ET inputs agreed to the nanosecond on this sample. At J2000 TT the TimeContext difference from the existing `crates/time/tests/spice_time_model.rs` vector was 2.4373041020327169e-14 s, above its 1e-14 s regression tolerance. These measure implementation differences. Align the convention, convergence failures and dET/dTAI before switching. Retain the existing tolerance.

## P2cb plan · S1 space safety service

1. Route spacesafety through an independent service. No source, dependency, discovery traffic or project exports. Point MCP and Skill at the single static catalog.
2. Consolidate covariance indexing in formats. Require all 21 lower entries with explicit presence. Reject conflicting upper values, negative variances and nonfinite entries. Missing data must never pass through a zero-filling parser.
3. Resolve two Earth satellites through one engine snapshot. Check revision, distinct objects, ICRF axes, exact common TAI epoch and units. The trusted private host must authorize the precise pair and both fields for this recipient immediately before each handoff.
4. Exercise the Rust boundary with a recording test double. Check denied and stale requests, missing data, restricted payloads and failures. Defer transport, covariance definiteness, conjunction and risk evaluation to S2.

### P2cb acceptance record

- The catalog regression initially returned `licensePending`. The updated catalog and the five focused engine and format tests pass. Each of the 21 covariance fields was independently omitted in a negative test. Synthetic covariance entries test layout only.
- An offline consumer depending only on the public engine used the two historical satellites in the bundled sample. Its local test double received one pair, rejected the next request and refused an incomplete covariance before review. No traffic, live authorization, collision-risk evaluation or proof of statistical validity.

## P2cc plan · H1 body identity

1. Record the public ephemeris catalog and typed hierarchy before migration. Preserve order, identifiers, labels, parents, bitwise radii, axes and every catalog-only body.
2. Maintain the 32 typed records in ephem once. Derive the corresponding rows of the 164-body catalog from those records. Keep the existing typed parent relation. Trace the const field mappings at a runtime boundary.
3. Generate the two API-compatible central body enums from one display order. Use the stable catalog code for project and renderer lookups. Keep strict renderer IDs and tolerant scenario parsing distinct.
4. Replay a separate Rust consumer and the project, renderer, host and WASM checks. No new physical parameters, propagation or coordinate algorithm.

### P2cc acceptance record

- The old typed and catalog views agreed on names and radii. The new public code lookup was absent before migration. An external Cargo consumer compared the ordered 164 catalog rows and 32 typed entries before and after the change. All 11,289 fixture bytes matched, including binary64 radius bits, NAIF IDs, parent links, labels, typed projections and reference axes. This tests preservation, not physical accuracy.
- A nonfinite displayed host previously passed the distance test. The failing regression now rejects it. Scenario parsing keeps its case and whitespace rules. Renderer codes remain exact. Both keep Earth, Sun, Moon first and reject catalog-only names such as Phoebe.
- Reuse the WGS84 axes from the math crate and AU from ephem. Include the two imported WGS84 binary64 values in the three geodetic formula evidence inputs. Numerical parameters and theorem statements remain unchanged. The 80,120-sample UT1 and polar motion replay was byte-identical to the T2 baseline.

## P2cd plan · T2 implicit ET

1. Lock the existing J2000 TT, UTC and velocity vectors. Implement a distinct checked implicit ET contract and evidence in STKCraft-time without changing the UNITIM route.
2. Check the real identities in mathlib4, exercise failure cases, compare both libraries on the pinned LSK and IERS grid, and run the provider gates.
3. Use a reviewed provider PR and verify GitHub and crates.io 0.2.10 only. Preserve binding checks. Switch the shared host adapter after registry verification and repeat the replay and workspace gates.

### T2 verification inputs

- Reuse the P2ca IERS grid and the catalog digest for `naif0012.tls`. Before the change, run the host at `2b48f57` against the provider candidate in a separate Cargo consumer. Compare ET and dET/dTAI by bits and inverse TAI by integer fields.
- The opt-in regression `cargo test -p stkcraft-ephem --test lsk_time replay_implicit_et_migration -- --ignored` takes the pinned bulletin path from `STKCRAFT_IERS_A`. In chronological order hash little-endian ET and rate (two f64 values), then the inverse provider seconds and nanoseconds (i64 and u32). The baseline uses rustc 1.99.1 on x86_64-pc-windows-msvc. Differences on another platform require evaluation of the individual fields.

### P2cd acceptance record

- [Time PR 8](https://github.com/spacelibres/STKCraft-time/pull/8) merged as `6bf24b632d9e8889a73df5fca00e5ee97fa6dd06`. [Release 0.2.10](https://github.com/spacelibres/STKCraft-time/releases/tag/v0.2.10) and the [registry package](https://crates.io/crates/stkcraft-time/0.2.10) resolve to that commit. Verified the four native archives against SHA256SUMS and checked for the MCP binary. Binding checks remained enabled, with PyPI and npm publishing skipped.
- The separate Rust consumer matched the host at all 80,120 epochs before switching. The replay after registry integration retained SHA-256 `abfb505b405af5f47e35aa7f278896afba8c995fd0ef318ea303198b92824d7d`. One host lookup now evaluates the fixed point once and applies dET/dTAI once. The coverage failure still returns an error.
- The [provider catalog](https://github.com/spacelibres/STKCraft-time/blob/6bf24b632d9e8889a73df5fca00e5ee97fa6dd06/docs/reference/algorithms.json) exposes `implicit_et`. The upstream audit checked 47 distinct theorems across 19 families and 111 generated witnesses. The three additions concern uniqueness under contraction, the correction derivative and a conditional rate identity. They do not establish floating-point convergence or physical accuracy.
- I1/I2 exercise local temporary accounts and a pinned ISS sample. With the OEM unbound the state request failed. After provisioning the pinned data, all six private tests passed. The deployed site and installed clients still require end-to-end checks.

### G2 preflight before changing the reader

- Use synthetic polynomials only. In ICRF on ET seconds from −1 to 1 use x = 3 + 2t + t² km, position (x, −x, 2x) and the analytic derivative. Evaluate 1,025 evenly spaced times including endpoints. Use one record for types 2 and 3. Use knots −1, −0.875, −0.55, −0.25, 0, 0.1875, 0.5625, 0.875, 1 for cubic Lagrange and two-node Hermite.
- The host and GeoCalc 0.2.15 agreed exactly for types 2 and 3. The largest absolute component differences (km, km per ET second) were (3.552714e−15, 1.776357e−15) for type 9 and (1.776357e−15, 6.994405e−15) for type 13. Both rejected ±1.1 s. These finite cases establish no general error bound.
- GeoCalc opens a path and loads the full DAF. The host verifies the opened file, supports bounded reads and interprets segment axes explicitly. G2 needs a public checked evaluator over supplied records or a bounded reader retaining the verified handle. Do not reopen a path after verification.
- WGS84 inverse comparison with GeoCalc 0.2.15. Generate ECEF inputs with the host forward formula at latitudes −90 through 90 by 1 degree, longitudes −180 through 165 by 15 degrees and heights −1, 0, 1, 400 and 35,786 km. For 21,720 samples, maximum absolute differences in latitude, wrapped longitude and height were 3.330670e−16 rad, 0 rad and 1.455192e−11 km, rounded up. At (x, 0, 0) km for x = 0, 1 and 40, GeoCalc returned coordinates while the checked host formula rejected the ambiguous normal. Preserve rejection and distinguish the legacy tuple API.

## P2ce plan · G2 bounded records

1. Freeze type 2/3 and 9/13 controls, raw kernel identities, ET units, frame declaration, record limits, ties and invalid cases. Use the published NAIF SPK definitions and the P2cd baseline.
2. GeoCalc owns the checked arithmetic for borrowed records. Its existing kernel path and the host must use one implementation. Keep window selection and the verified read handle with the reader. Check exact results, scientific scope, Rust clients and hostile inputs before publishing.
3. After registry verification remove the duplicate host evaluators. Retain coverage, time-scale and frame decisions in their original layers. Rerun both kernel modes, velocity conversion, independent controls, workspace and WASM gates. Keep non-equivalent geodetic branches explicit.

4. Qualify GeoCalc WGS84 forward and inverse transforms in an isolated host. Check axis order, poles, finite range, equatorial fold and height branch. Preserve the public tuple convention at the centre. Retire equivalent iterations only after independent EPSG, grid and adverse checks. Document any incompatible scope.

### P2ce · G2 isolated validation

- Follow the [NAIF SPK record layouts](https://naif.jpl.nasa.gov/pub/naif/toolkit_docs/C/req/spk.html). GeoCalc `spk::records` takes borrowed epoch tables, records and ET seconds. The host retains verification on the open handle, block reads, segment selection, axes and TAI velocity conversion. Type 2 differentiates the series with radius scaling, type 3 reads independent rates, type 9 interpolates six columns and type 13 uses positions and first derivatives. A type 13 singleton evaluates the nearest tangent only within declared segment and table coverage. The fixed-length binary PCK adapter only shares coefficient arithmetic. It keeps the existing angle and coverage conventions. Variable interval support remains unverified.
- Resource limits are 24,578 binary64 words per record and host windows of 64 and 32 states for 9 and 13. An extreme directory size reproduced addition overflow before the change. Validate before conversion and compare the checked product with the payload size. Reject nonfinite results. For detached types 2 and 3 check closed ET bounds and retain the original normalization. Test both endpoints at midpoints ±1 s and radius 0.1 s with their exterior binary64 neighbors. Clamping would shift the linear series by four ULP in this example. Seed a path with the signed first edge to preserve negative zero.
- For a complete segment, share `ChebyshevSelection`. Three intervals of 0.2 s yield a directory stop of 0.6000000000000001 s while the final midpoint plus radius gives 0.6 s. Detached checks initially rejected a covered state. Check descriptor and directory edges per [SPKW02](https://naif.jpl.nasa.gov/pub/naif/toolkit_docs/C/cspice/spkw02_c.html) and [SPKW03](https://naif.jpl.nasa.gov/pub/naif/toolkit_docs/C/cspice/spkw03_c.html). Enforce the closed descriptor strictly. Beyond a reconstructed record edge, check the half interval, midpoint slot and gap bound in upstream REVIEW-036. Preserve ET and original output arithmetic.
- The first integration shared arithmetic only. The P2cd polynomial showed six low-bit differences at two type 9 nodes. Replay of GeoCalc's pinned `tests/golden/spk_interpolated.bsp` and companion `_geometric.csv` then found 120 differing components across 321 type 9 and 13 states with centre 0 and source and output frame code 1. The largest absolute position component discrepancy was 917.772757647559 km. At a type 13 singleton tie, selecting a different tangent can change the state substantially. See upstream `docs/science/REVIEW-036.md` for hashes and the counterexample.
- This evidence changed the selection contract. Share GeoCalc's window implementation. Even widths use the preceding bracket at an exact interior node. Odd widths compare binary64 distances and select the later node on ties. The host calls `window_start`. The native reader uses a directory block with absolute offset. OEM retains its own midpoint rule. All components of the 321 states then agreed bitwise. The four P2cd fixtures at 1,025 epochs each also agreed bitwise for all 4,100 file queries. Independent Rust replay of the 12,621 GeoCalc reference states found no bit differences.
- All components agree bitwise for the 12 P2cd DE440s states. External checks include JPL `testpo.440`, independent position differences, verified blocks, cross-kernel trajectories and lunar orientation. Check the EPSG 9602 North Sea WGS84 control at the published precision. Across 21,720 grid inputs from P2cd the host inverse agrees bitwise after axis reordering. Maximum round-trip errors against the input, rounded up, are 3.330670e−16 rad in latitude, 2.220447e−16 rad in longitude and 2.182788e−11 km in height. Reject the centre and non-unique or degenerate equatorial normals. Preserve the legacy tuple convention at the centre.
- `cargo xtask lean` audits Clenshaw steps, radius scaling, equivalent Neville weights and a Hermite derivative step in `Stkcraft.module_spk`. `Stkcraft.module_fold` covers the equatorial quadratic, ties and regular branch boundary with e denoting squared eccentricity. `Stkcraft.module_window` checks window bounds, anchor and bracket containment, the tie comparison and the value and derivative of a single-node tangent. These real identities leave file handling, convergence, rounding and end-to-end correctness open. GeoCalc SCI-027 remains OPEN. Sample discrepancies are not accuracy bounds.

### P2cf · E2 atmosphere and orbital drag sequence

1. Pin discovery and atmospheric responses from SpaceEnv 0.1.65 MCP. Check geometric altitude for US1976 and GTD7D effective density for NRLMSISE-00. Never import the service sources, exchange internal epochs or infer missing activity.
2. Check SI scaling, corotation and zero relative speed against the [NASA drag equation](https://www1.grc.nasa.gov/beginners-guide-to-aeronautics/drag-equation/). Reproduce the speed unit, tolerance and terminal RKF45 step defects first. Sample both integrators at every stage and keep the legacy exponential entry identifiable.
3. Bind host review to the revision, Earth satellite, EOP, drivers and each disclosure. Test distinct positions at equal epochs, malformed responses, revocation and replay. Exercise the real service through an independent Rust process. Keep projects read-only and prohibit automatic launches or fallback.
4. Audit unit scaling and dissipation in Lean and record the proof limits. Validate Rust, WASM, the catalog, Skill, bilingual history and workspace.

#### P2cf verification record

- **Drag units**. Both velocity factors formerly used km/s in the SI expression before dividing the acceleration by 1000. At a fixed relative velocity this loses a factor of one million. Atmospheric corotation was also omitted. A synthetic equatorial case at 201 km, tangential velocity 7.5 km/s, area 20 m², mass 1000 kg and Cd 2 returned 2.7660134638732995e-13 km/s². Independent conversion using the same exponential density and corotating air gave 2.4234602325544864e-7 km/s². Tests check the SI magnitude and direction separately. A relative velocity of 3, 4, 0 km/s at 2e-12 kg/m³ gives 0.001 N. Drag vanishes at rest relative to the air.
- **Integration**. On the 300 s case the original RKF45 gave the same 0.021610580788490034 km difference from a 1 s step RK4 reference at tolerances 1e-3 and 1e-12. Extending a final 0.25 ms interval produced a 0.005744334055878458 km deviation from first-order drift. Normalize each fourth-to-fifth order difference by the larger state norm with floors of 1 km and 1 km/s. Divide the maximum of these two errors by the requested tolerance. Require finite components and a ratio at most one. Bound the controller floor by the configured maximum and 1 ms. Limit the final step to the remaining duration. Tested a 0.1 ms maximum, both directions, retries, revocation and budget. These checks provide no global error bound.
- **Live process**. Supply the absolute executable path in `STKCRAFT_SPACEENV_MCP`, the independently verified `STKCRAFT_SPACEENV_SHA256` and the `STKCRAFT_IERS_A` file privately. Run `cargo test --locked -p stkcraft-engine --test spaceenv_mcp -- --ignored --nocapture`. This run used SpaceEnv 0.1.65 executable SHA-256 `6444aece906f1824792f580df53994628a53a92512cc7b93d9d476a348b8dda8` and IERS Bulletin A input `f7c0e9e5033b92ecd2488cf20cdf015c8aa2229f3153eceafd17d862b19fc961`. Neither ships in the product. Normal tests start no service.
- **Scope**. US1976 returned 1.2249991558877122 kg/m³ at geometric height zero. At day 172, UTC 29000 seconds, 60° N, 70° W, geodetic height 400 km, apparent solar time 16 h, both fluxes 150 sfu and daily Ap 4, NRLMSISE-00 returned effective density 4.075421960521622e-12 kg/m³. Solar time and activity are explicit synthetic controls. An independent Cargo project also compiled the public API and ran this test. Both runs advanced the built-in sample 10 seconds from its TLE epoch using four RK4 stages with predicted EOP flagged. After stopping the process, ordered replay matched the state and digest. No user project or assumed weather observations were involved.
- **Limits**. With pinned Lean 4.7.0 and mathlib, `Stkcraft.module_drag` checks the real-number unit conversion, nonpositive acceleration dotted with relative velocity, and the positive tolerance criterion. Floating point, integration convergence, atmospheric models and HPOP as a whole remain unproved. Existing TLE initialization, simplified gravity and third-body assumptions remain. Ordinary `drag:true` retains the old profile. Recompute historical results. Production authorization, observed activity feeds and cross-client replay still need acceptance.

### P2cg · E1 field and radiation responsibilities

1. Reuse the pinned standalone SpaceEnv 0.1.65 process. Register local IGRF14, WMM2025 and the four AE8/AP8 maps in an opt-in Rust test. Check actual metadata and missing states with explicit control points. No linking, redistribution or automatic downloads.
2. Share discovery, envelopes and single-use permits with the atmosphere route. Check tool and provider identity, input pins, unique IDs, model domains, units, ordered samples and missing states in the adapter. Keep the models in SpaceEnv.
3. Use the mission snapshot for WGS84 and the time adapter for UTC decimal years. Retain EOP evidence and NED units. Require separately sourced historical L, B/B₀ and energies for radiation. Do not infer historical coordinates from geographic states. Review the exact arguments and project revision before each call.
4. Run adversarial tests, live MCP and independent Rust integration, and scoped Lean checks. Update discovery, Skill, bilingual plans and version notes before workspace and WASM verification.

#### P2cg verification record

- **Reproduction**. Use the P2cf executable, pin, IERS file and command. Set `STKCRAFT_COF_DIR` and `STKCRAFT_AE8AP8_DIR` to the coefficient and map directories. Supply the original [NOAA WMM2025](https://www.ncei.noaa.gov/sites/default/files/2025-02/WMM2025_TEST_VALUES.txt) file in `STKCRAFT_WMM2025_TEST_VALUES`, SHA-256 `ae289c94e2200e4deeae2dfdedf543a8a0e93096512b30d6a754199731f570d0`. The `REGISTERED` table in `crates/engine/tests/spaceenv_mcp.rs` pins flags, filenames and digests for six inputs. Only selected files are registered with the local read-only process. No files or model sources ship with this adapter. Both the workspace engine and an independently compiled Rust client exercised the public interface.
- **Ownership**. Atmosphere, field and spectrum calls share `stkcraft_modules::environment` validation and `SpaceEnvPermit`. The prior atmosphere API remains available. `Epoch::model_utc` derives the day and decimal year. Follow the zero-based day in [MIL-PRF-89500B](https://www.ncei.noaa.gov/sites/default/files/2025-04/WMM%20MIL-PRF-89500B%20pdf.pdf) §3.2 with actual days in the year and nominal seconds of the UTC day. Reject inserted seconds. If binary64 rounds into the following year, only the year fraction is unavailable. This adapter bounds WMM2025 to 2025 inclusive through 2030 exclusive and WGS84 heights from −1 to 850 km. The IGRF14 registration specifies 1900 to 2030 and −1 to 600 km, subject to mission UTC coverage.
- **Field**. `object.subpoint` and `Engine::sample_spaceenv` share `Engine::geodetic_point`. Stored sites retain their coordinates. A redundant forward and inverse projection had changed 120° E to 119.99999999999999°. IGRF14 at 0, 5, 10 and 30 TAI seconds after the sample TLE epoch retained predicted EOP flags. At 5 seconds the request used 2026.8525355286038 and the actual service echoed 2026.852535528604. Exact mode rejects the discrepancy. This replay explicitly approved an adjacent value and retained the evaluated inputs. This is a transport observation.
- **Independent reference**. Used all 12 NOAA test cases at 2025.0 and 2027.5, heights 0 and 100 km and three coordinate pairs. Expressed 240° as 120° W. The service supplies X, Y, Z and F. The test computes H from X and Y. Maximum absolute differences for X, Y, Z, H and F were 0.048186071, 0.044023024, 0.048682588, 0.049992965 and 0.045380657 nT respectively. All 60 comparisons were within half of the 0.1 nT display interval. This measures agreement with the published table only.
- **Radiation**. Use the [SpaceEnv](https://github.com/spacelibres/STKCraft-SpaceEnv/blob/3598e1e0c0ab8f4e7b79a3b7e34ae9b3c6c11902/docs/MODELS.md) historical ranges of L from 1.2 to 12 for electrons and 1 to 11 for protons, with B/B₀ from 1 to 1000. Exercised all four maps at L 1.2, B/B₀ 1 and thresholds 1 and 4.99984375 MeV in integral and ±0.001 MeV differential modes. Both AE8MAX spectra explicitly returned the second value as unavailable. Keep it missing and distinguish this from a service failure. This checks the interface. No independent radiation benchmark was used.
- **Proof scope**. Lean 4.7.0 and pinned mathlib verified `Stkcraft.module_environment` for real-number year bounds, equivalent two-sided energy constraints, tesla to nanotesla and area unit relations. Floating-point parsing, service implementation, harmonic field and historical map algorithms are unproved. Production authorization, cross-client delivery and independent accuracy remain separate acceptance items.

### P2ch · F2 proof bundle and host responsibilities

1. First reproduce an audit binding accepting a different formula ID. Bind the statement, scope, open obligations, toolchain and axioms. Preserve the complete table comparison and digest checks.
2. Export eight controlled inputs and scoped claims from one Lean audit. Preserve the file order and digest rules. Bind Rust functions, constants, dependencies, regression vectors and output certificates only in the host.
3. In an isolated copy without the entire `formal` directory, disable Cargo networking and check the pinned bundle against the host sources. Alter a source and recompute every sender digest. Require rejection by the host.
4. After an approved independent release, pin the version and compare theorems, axioms, sources and outputs before removing local theorem copies. The [assembly plan](../../module-assembly.md) owns the division of work and commands.

#### P2ch verification record

- **Review boundary**. The formula ID substitution regression failed at `bind_audit` before the fix and passed afterwards. The original full comparison remains. Tested repeated axioms, renamed or changed claims, missing scope, forged digests, duplicate keys, extra paths and input above 512 KiB. No supplied code or Lean source was executed.
- **Artifact**. Two local audited exports produced 69,202 bytes each with SHA-256 `2191354449086ec0d070a90e0f877d277a4dbf52edd083de0417bbfd4ace1643`. Lean 4.7.0 and mathlib `a45ae63747140c1b2cbad9d46f518015c047047a` checked 44 scoped claims. The host separately rechecked six output certificates and excluded them from the portable claims.
- **Isolation**. The offline copy without `formal` checked 44 records, the fixed-width interval model and the formula documentation. Adding one newline to proof source and repinning the file and bundle still failed the host binding. No independent proof release or local source removal occurred. All 44 algorithms still lack whole-implementation proofs.

### P2ci · G2 owner surfaces and site states

1. Compare owner-fixed velocities in the scenario and command APIs. Reproduce inconsistent handling after a public coordinate field changes.
2. Obtain axes from the body catalog and delegate forward conversion to GeoCalc. Share stationary states and rotation availability checks. Preserve separate semantics for stored coordinates, owner-fixed states and inertial motion.
3. Register the formula, units, source and proof limits. Generate facility, target and sensor skills. Reject incompatible prior evidence and verify sites with an independent Cargo project.
4. Check existing project replay and WASM. Keep the remaining H4 conditions in the [assembly plan](../../module-assembly.md).

#### P2ci verification record

- **Before the fix**. For a site on Mars at latitude 47°, longitude −117°, height 0.5 km and −60 TAI minutes from the sample epoch, the old scenario path subtracted the body center from inertial positions and differenced the results. Its stationary X velocity was −1.8357468434260227×10⁻⁸ km/s. A second regression changed a public latitude to 91° and the inertial path accepted it. Both tests failed before the fix and passed afterwards.
- **Model**. Use the fixed axes and normal height defined by [NAIF GEOREC](https://naif.jpl.nasa.gov/pub/naif/toolkit_docs/C/cspice/georec_c.html) and the forward relation in [EPSG 9602](https://epsg.io/9602-method). The existing catalog supplies axes. Compare planetary values with [PCK00011](https://naif.jpl.nasa.gov/pub/naif/generic_kernels/pck/pck00011.tpc), retaining WGS84 for Earth. The catalog models the Moon as a sphere of radius 1737.4 km without terrain. Ownership and rotation availability stay in the host.
- **Measurement**. The workspace and an independent Cargo project ran `surface_geometry` against the public command interface with five synthetic sites each for the eight planets and Moon at −5 and 120 TAI minutes. After subtracting input height along the specified normal, the maximum deviation of axis-normalized radius from one was 6.8833827526759706×10⁻¹⁵. Maximum Euclidean discrepancy between the unit surface gradient and specified normal was 4.719753818660516×10⁻¹⁵. Both checks are dimensionless. Fixed positions matched by component between epochs and fixed velocities were zero. No ground truth, attitude accuracy or STK parity was measured.
- **Proof**. Under trigonometric and curvature identities, `Stkcraft.spheroid_site` reuses `normal_foot` to show the three-dimensional foot lies on the surface and normal projection recovers signed height. Axis selection, floating-point functions and the executable GeoCalc implementation remain unproved. The previous bundle with 44 claims was rejected. Knowledge version 113 has 45 scoped claims with six separate output certificates.

### P2ck · T2 and H4 external LSK dates

1. Check replacement and incremental assignments against [NAIF text kernel semantics](https://naif.jpl.nasa.gov/pub/naif/toolkit_docs/C/req/kernel.html) and [time system documentation](https://naif.jpl.nasa.gov/pub/naif/toolkit_docs/C/req/time.html). Reproduce the missing-date case and preserve the baseline replay.
2. Bound and merge assignments in the ephemeris reader. Delegate calendar decoding to the independent time library's `parse_kernel_date`. Check effective midnights, source order and unit steps. Reject invalid dates and never use a calendar literal as ET.
3. Check TAI ordering in Lean. Exercise dates and failures in a separate Cargo project. Check file identity, policy and ET replay through the engine.

#### P2ck verification

- **Baseline**. The reader folded parentheses from two vectors into a date and rejected the second assignment. It treated a numeric vector without dates as an absent table. Both regressions failed before the fix and passed afterwards. The reader now replaces on `=` and appends on `+=`, preserving block order and kernel size limits.
- **Ownership**. External `stkcraft-time` 0.2.10 resolves the month and calendar. The host's `LskLeap::from_delta_at` accepts UTC midnight with a four-digit year, three-letter month and one or two day digits. It rejects expanded years, rolled dates and fractional offsets. Check decimal, E and D forms exactly in the host range of 0–100 s. Limit the final table to 128 rows with adjacent steps of ±1 s. These are host limits. UTC policy and project format remain unchanged.
- **Replay**. A separate Rust project checked 1972–2371 against chrono, accepting 146,097 valid days and rejecting 2,703 invalid days. Archived naif0012.tls has SHA-256 `678e32bdb5a744117a467cd9601cd6b373f0e9bc9bbde1371d5eee39600a039b`. Split the 28 records at all 27 boundaries and compare against direct provider parsing, checking 756 date and offset pairs. The 80,120 combinations of ET, derivative and inverse epoch with pinned IERS A data retained the P2cd digest. This measures same-platform compatibility only.
- **Rejection and scope**. At the 2016 leap second, two synthetic assignment layouts yielded bit-identical ET. Swapping their digests failed. Moving the last effective date by one day prevented managed installation without changing the kernel generation. Manual inspection remained available but mission evaluation failed. `cargo xtask lean` audited `Stkcraft.module_lsk`. Given ordered UTC midnights and an offset change of ±1 s, effective TAI instants remain ordered. Consecutive dates differ by 86,399 or 86,401 s under these assumptions. Parsing, source data and the whole time algorithm remain unproved.
- **Cross-library check**. The separate P2ce Rust consumer used pinned DE440s and the same LSK at four epochs including the 2016 leap second and the effective date of [28th CGPM Resolution 5](https://www.bipm.org/en/cgpm-2026/resolution-5). For the Moon and Sun relative to Earth and Earth relative to the solar system barycenter, all 12 states matched componentwise by bits for position and velocity between host block reads and direct GeoCalc reads. Reconstructing position from angles and radius gave a maximum absolute component difference of about 2.98×10⁻⁸ km. Both paths share the algorithm. This check cannot establish absolute accuracy or STK parity.

### P2cl · Shared project snapshots for I2 and H4

1. Reproduce the difference between the desktop reader and web computation with one archived ISS project. Check how explicit verification, background validation and history restoration handle detached OEM and GM references.
2. Keep detachment in the scenario library. Reuse OEM verification and EOP loading in the engine. Hosts supply independently selected local files. Loading creates no edit history and metadata edits need no scientific files.
3. Compare interfaces locally on the same revision and inputs. Keep revocation, account isolation and revision conflict checks. Production acceptance remains under I1 and H5.

#### P2cl verification record

- Before the change, the desktop reader could not query the archived ISS body-fixed state. OEM reverification attempted to open a placeholder. Synchronous GM validation also passed the placeholder to the file reader. All three regressions failed before the change and passed afterwards.
- A temporary account authorized the archived ISS download. The local web computation route, desktop read-only interface and in-process read-only MCP produced equal JSON values for `scenario.info`, `object.list`, `timeline.list`, `object.state` and `timeline.compute`, including decoded text and structured MCP replies. The state request used zero elapsed TAI minutes. The Europe timeline used a two-object minimum and included source transitions.
- Separate checks covered source mismatches, multiple OEM satellites, reverification on undo and redo, project replacement, pinned IERS data and exclusion of the local orbit path from the saved document. This change reuses existing algorithms and adds no formulas or proofs. Agreement across shared code paths cannot establish independent accuracy. Production sign-in, packaged clients on other platforms and external safety services remain unverified.
- A separate Cargo consumer ran the same public integration test. Reproduce with `cargo test -p stkcraft-engine --test project_snapshot -- --ignored` using the trusted P2az archive and matching OEM and IERS A files. The test pins both full SHA-256 digests. From elapsed TAI minute 0 through 1,440 inclusive, each minute compared native and portable states in ICRF and the body-fixed frame. All 17,292 components of the 2,882 states were finite and bit-identical for position in km and velocity in km/s.

### P2cm · S1 handoff checks and the local S2 prerequisite

1. Reproduce an indefinite covariance passing structural checks before consent. Keep field presence, symmetry and row order in CCSDS, numerical validation in mathlib and checks on both objects in the engine.
2. Apply the Schur complement criterion in Boyd and Vandenberghe, Convex Optimization, Appendix A.5.5. Multiply the 21 finite binary64 entries by the same positive factor for integer operations. A positive pivot leaves `pC − bbᵀ`, a zero pivot requires a zero residual column and a negative pivot fails. Do not add tolerance, clip negative values or repair a covariance.
3. Use one formula ID in the review path, knowledge pack, bilingual catalogs, tests and evidence. The private host authorizes individual requests. The independent service owns encounter and risk computations.

#### P2cm verification

- A three-axis block with unit variances and −0.75 covariances had quadratic form −1.5 along the all-ones vector. Handoff succeeded before the fix. An invalid covariance on either object now prevents both review and delivery. A valid rank-one input retained all 21 bit patterns.
- An independent principal-minor expansion checked 15,625 embedded symmetric three-dimensional blocks and 192 Gram and perturbed Gram cases. A separate Cargo consumer ran the public test in `crates/mathlib/tests/covariance.rs`. Its 390 assertions cover 30 power-of-two scalings of a rank-five matrix and adjacent floating-point values along each diagonal. Replay with `cargo test -p stkcraft-mathlib --test covariance`.
- With pinned Lean 4.7.0 and mathlib4, `Stkcraft.covariance_pivot` proves one real reduction step. All 46 scoped theorems passed the axiom audit. A separate offline check matched the exported bundle digest and source. Bit decoding, integer operations and the full loop remain unproved. All 21 private workspace tests and 68 CLI tests including archived inputs passed.
- Positive semidefiniteness cannot establish calibration. S2 recipient, transport and encounter-result verification still depend on I1. No states or covariances went to an external service.

### P2cn · Project boundary for I1, I2 and S2

1. Reproduce inconsistent handling of the same revision across entry points. Share revision syntax and ownership checks. Preserve storage formats, scientific inputs and computation models.
2. Reuse the S1 numerical exchange and P2cl snapshot in a trusted private host. A decision covers the exact objects and values for one handoff. Recheck access without relying on a local authorization cache.
3. Exercise acceptance and denial with temporary browser and desktop sessions. Operator interaction, production identity and the independent service still need separate acceptance.

#### P2cn verification

- The project page rejected revision `01` while computation succeeded and the form accepted a write. Both now reject the alternate spelling and revision `1` still opens the same project. Desktop downloads reject multiple revision values.
- Checked both objects' ICRF positions, velocities and covariance fields through both session types on a synthetic fixture. Cross-account use, channel confusion, a different load, missing covariance, cancellation and concurrent save, deletion or logout prevented delivery. The test sent no project data externally. The synthetic covariances test interface semantics only and cannot support risk assessment.

### P2co · G2 attitude and local axes

1. Reproduce the old identity fallback for a nonfinite matrix and the sign convention mismatch for valid rotations. Preserve each ephemeris translation solver.
2. Route conversion through the GeoCalc binding and share matrix primitives, quaternion multiplication, local axes and state assembly. Register formula IDs, assumptions, order and evidence scope.
3. Check results, errors and traces against an independent rotation, the previous Earth vector path and verified whole kernels. Recheck the real identities with Lean.

#### P2co verification

- A separate Cargo consumer ran `crates/ephem/tests/attitude.rs`. Four oblique axes each used integer degrees from −360° to 360° plus π ± 10⁻¹² rad, giving 2,892 cases. Absolute differences from Rodrigues rotation were below 10⁻¹⁴ per vector component. Another 48 hourly Earth samples covered four local frames each. This dimensionless threshold applies only to regression.
- Opened DE440s with its catalog digest and checked five epochs each for Earth, Moon and Sun. Attitude and nominal spin agreed across both sources. JPL `testpo.440` independently checked translation components. Physical orientation accuracy cannot be inferred from a translation kernel.
- Lean and the axiom audit checked 48 scoped propositions. See [formal methods](../../formal-methods.md) for the two new claims and open obligations. Sign changes near half turns preserve rotations. Time series still need explicit continuity handling.

### P2cp · H4 replay with multiple sources

1. Reuse scenario limits, portable references and the engine OEM verifier. Only the authorized host supplies explicit digest and local path pairs. Never match objects by list order.
2. Check compatibility, failure isolation, history and output guards. Compare native and portable states with archived data in a separate Rust consumer.
3. Replay the web route, desktop read-only API and MCP with temporary accounts. Keep configuration and account logic private.

#### P2cp verification

- Before the fix, direct in-memory edits could exceed 16 OEM identities. Output checks accepted the original location after a file changed. Both regressions now pass. Cases also cover aliases, distinct interpolation policies, duplicate digests, reversed order, unused entries, rechecking, rename, undo/redo and replacement.
- A separate Cargo consumer ran `crates/engine/tests/project_snapshot.rs` with the P2az project, pinned daily EOP and both archived ISS files. Each encoding matched its own native states bit for bit across 5,764 finite six-component states sampled every TAI minute from 0 to 1,440 in ICRF and body-fixed frames. Both files describe the same spacecraft and cannot represent independent observations or an encounter.
- Seven queries matched across the local web route, desktop read-only API and MCP for the dual-source project. The replay also checked account isolation and revision conflicts. Production identity, installation on other platforms and remote space safety were not exercised.

### P2cq · H4 session GM and Earth orientation

1. Keep source identities and limits in the scenario library. Resolve authorized selections in the engine through the existing text kernel and frame verifiers. Retain both legacy entry points.
2. Check session isolation, shared files, replacement, background reports, output protection and project switching. Replay native results in a separate Rust consumer. The private host owns account, revision, file selection and opt-in policy.
3. Record constant identity, usable frames and unsupported dynamical conventions separately. Verification here measures neither algorithm proofs nor STK agreement.

#### P2cq verification

- Moving one document into another engine previously preserved its verification. Summarizing two bodies from one PCK read it twice. The regressions now reject cross-session reuse and require one read. Synchronous and background checks passed with synthetic TT-scaled elements.
- A separate Cargo project ran `crates/engine/tests/project_snapshot.rs`. Archived ISS states with CIO at 0, 1, 360, 720, 1080 and 1,440 TAI minutes matched the native loader bit for bit across 12 six-component states in ICRF and body-fixed frames. Missing tables disabled body-fixed states and preserved ICRF.
- Both GM bindings, 399 and 301, matched the pinned DE440 text kernel. Both loaders refused to publish synthetic TDB-scaled element states without a spatial scale identity. These results check loading and replay consistency only.

### P2cr · F2 independent offline proof replay

1. Transfer the eight pinned inputs with their licenses to the provider project. Expose a read-only Rust interface. Generate JSON from the audit and maintain one set of propositions.
2. Bind the captured source tree to the host's Rust records and axioms before compilation. Compile the snapshot in a fresh directory. Disallow external updates to host evidence. Read bundles as data only.
3. Disable Cargo networking and repeat verification in a host copy without `formal/`. Compare exports with the package bytes read by a separate Rust consumer. Follow the [integration standard](../../module-assembly.md) for release and migration.

#### P2cr verification

- Local `STKCraft-MathLib4` 0.1.0 candidate `498494ed9c005440aad57289e997fb25adad1ae8`. All eight Git blobs matched host revision `85c352b`. Formatting, Clippy, packaging, tests of the unpacked crate, a Windows release build and a WASM check passed. The crate has no runtime dependencies.
- The previous loader accepted an empty input. Regressions cover empty, missing, oversized and nonregular files, malformed line endings, stale build products and attempted external evidence writes. Appending one LF to the proposition file failed host verification without writing an export.
- Both runs used the same trusted Lean 4.7.0 and mathlib cache. The full workspace and an isolated copy without `formal/` each verified 48 scoped statements, their axioms and six host output certificates. A separate Cargo consumer read the unpacked library and compared the embedded JSON byte for byte with both exports. The 76,230 bytes had SHA-256 `0f8676560e56509fe2c27192c164180d52b19ecf91fe0420b7822e1d0aeb359d`.
- This measures integration and reproducibility. All 48 algorithms still lack full refinement proofs. No release, removal of local proofs or runtime dependency change took place.

### P2cs · Replaying historical timelines with the independent proof provider

1. Check historical digests and reject obsolete bindings. Load the pinned P2az projects from `STKCRAFT_P2AZ_DIR` with the XML OEM and daily EOP selected by the host via `STKCRAFT_ISS_OEM_XML` and `STKCRAFT_IERS_A`.
2. Retain the archived JSON in the corresponding `STKCRAFT_P2AY_DIR`, `STKCRAFT_P2BI_DIR`, `STKCRAFT_P2BM_DIR`, `STKCRAFT_P2BP_DIR` and `STKCRAFT_P2BS_DIR` directories. Run `cargo test -p xtask --offline --locked -- --include-ignored`. Both original and current results have full pins in `xtask/src/proofs/archives.rs`.
3. Recompute and compare Rust and read-only MCP responses. Check the new integer claims with the F2 provider. Preserve the original files.

#### P2cs verification

- All seven optional replay tests initially failed. The six historical files matched their original pins. The current formula input digest differs and WGS84 surface provenance was added. The host rejects the old bindings. The new comparison also rejects a one-nanosecond change, a different object, an invalid digest or an unexpected field.
- All 47 xtask tests passed with these inputs. Independent Rust replay and the shared test loader produced identical result digests. Rust and MCP matched in fields and serialized bytes. Windows, membership, filters and totals matched the historical replies after separately checking the provenance changes.
- The independent provider audit used `--groups at-least 5143532409668` with the six current files and their respective digests. A Rust consumer matched all output digests and checked that the six instance axiom lists were empty. Two outputs have ordinal selection, one has declared grouping, one a difference and one a fixed offset. The checks refer to reported integer nanoseconds on TAI. Solver accuracy, Rust refinement and STK agreement remain unverified.

### P2ct · H4 shared replay for engine commands and proof tooling

1. Reproduce command failures using the reviewed P2cs files and the original P2bp `clip-1-2.json`. Check interval extrema, gap extrema, zero offset and source differences.
2. Use `tests/support/timeline_replay.rs` for both generations of digests, project input, source binding and comparisons. This supersedes the P2cs test registry. Each adapter checks its own command or proof requirements. Read archives without following embedded project paths.
3. Run these checks against the same inputs. Snapshot tests also need the P2cq CIO, GM and dual OEM inputs.

```text
cargo test --locked --offline -p stkcraft-engine --lib param_spec_tests:: -- --include-ignored
cargo test --locked --offline -p stkcraft-engine --test project_snapshot -- --include-ignored
cargo test --locked --offline -p xtask -- --include-ignored
```

#### P2ct verification record

- Four engine tests initially failed. After recomputation, 23 command parameter tests, three snapshot tests and 49 verification tool tests passed. Windows in seven historical results across two projects matched an independent Rust consumer's replay. Current read-only MCP and Rust responses matched byte for byte.
- Difference and offset requests with stale source sets failed. The same pair across distinct project ranges cannot exchange their result digests. Project format, user permissions and runtime algorithms remain unchanged.
- The independent provider ran the Lean 4.7.0 audit again using the P2cs grouping rule. An independent Rust consumer checked seven results, proof source digests, formula bindings and empty instance axiom lists. Two results include differences. The audit covers reported integer time relations only. Physical pass timing accuracy remains unmeasured.

### P2cu · H4 common startup for trusted projects

1. Reproduce an extra edit on startup with `--eop-file` and the report error exposing a path. Retain undo for an explicit user `eop.load` command.
2. Move trusted file startup into the Rust engine. Desktop, CLI report and render, MCP startup and the compute service use `Engine::open_native_project`. Keep the project path and the host's daily selection separate. Validate saved bindings before switching projects. Authorized hosts still supply detached data. Both paths share daily restoration.
3. Use the two trusted P2az ISS projects with pinned OEM, IERS A and CIO tables. Check success, rejection, changed inputs, history and switching projects. Use the P2cq snapshot inputs with `STKCRAFT_ISS_PROJECT` pointing to the original P2az Europe file.

```text
cargo test --locked --offline -p stkcraft-cli --test cli -- report_rejects_missing_project mcp_daily_eop_matches_native --include-ignored
cargo test --locked --offline -p stkcraft-ui-egui --lib -- native_open_failure workflow_create_edit_delete_cancel_save_open_and_recent
cargo test --locked --offline -p stkcraft-server -p stkcraft-engine --lib --bin stkcraft-server --test project_snapshot -- native_project cio_reopen_requires native_and_detached service_startup_uses replay_pinned_pck two_iss_encodings --include-ignored
```

#### P2cu verification record

- Both initial CLI tests failed. After the fix, read-only MCP replays with each prediction policy reported a clean history and report failures omitted the project path. Desktop tests covered saving, reopening and retaining edits on failure.
- A separate Cargo consumer opened both projects sequentially. Each time it first supplied a wrong daily file and checked that the session was intact. Native and detached timelines agreed and both digests matched P2ct. This checks project assembly. Independent trajectory accuracy and STK agreement remain unmeasured.
- Replayed ISS using P2az Europe at each minute from 0 through 1440 relative to the scenario epoch, including both endpoints. All position and velocity components in ICRF and the mission body-fixed frame were finite and bitwise equal at all 1441 epochs. Both the separate command sequence and native startup matched the detached snapshot.
- Three engine cases, three snapshot cases and one compute service case passed. Explicit restoration failed when required CIO tables were absent. The in-process read-only service route returned an ITRF state with the expected daily table digest. These tests opened no listener, used no live accounts and made no network calls.

### P2cy · Shared spacecraft clocks and DAF directory for T2, G2 and H4

- Follow the [module plan](../../module-assembly.md). The time provider owns type-1 clock partitions, rates and conversion in both directions. The host verifies original inputs, leap policy, spacecraft, instrument and frame. SPK, binary PCK and CK share one directory check. A regression reproduced the SPK reader accepting reversed bounds before the fix.
- Set `STKCRAFT_SCLK_DATA` to the time provider’s [tests directory](https://github.com/spacelibres/STKCraft-time/tree/6bf24b632d9e8889a73df5fca00e5ee97fa6dd06/tests). Set `STKCRAFT_SCLK_LSK` to the original `naif0012.tls` used for these references, SHA-256 `254526ada55fea22f0ac929f67782556a364ac87b9efb4318626ec46d897d30b`. The test pins both clocks, the LSK and `golden/sclk.csv` by content. A different file with the same name fails validation.
- Set `STKCRAFT_GEOCALC_GOLDEN` to the geometry provider’s [tests/golden directory](https://github.com/spacelibres/STKCraft-Geocalc/tree/f256d21f62fcc419d6c34bc2ea94d46f6d2562bb/tests/golden). Both external replays are skipped by default. To run just these two use `cargo test --release --locked --offline -p stkcraft-ephem --test spacecraft_clock -- --ignored --nocapture`.

#### P2cy verification

- The archived N0067 floating-point references covered 1430 tick-to-ET cases and 4287 inverse cases for MRO, plus 1289 and 3865 respectively for JUICE. All 10871 results matched bit for bit. The Rust replay did not invoke CSPICE.
- An independent Rust consumer read CK4, CK5 and CK6 through the public API by instrument and frame. It checked 12, 64 and 16 segments respectively against the GeoCalc 0.2.16 catalog for file index, binding, type, angular velocity flag and original ticks. It separately checked both TDB endpoints against the synthetic calibration. The host test also checked rejection of big-endian CK.
- The full replay also requires the verified local ephemeris and lunar kernels and `STKCRAFT_DE440_TESTPO` pointing to `testpo.440`. Run `cargo test --release --locked --offline -p stkcraft-ephem --lib --test spacecraft_clock -- --include-ignored --test-threads=3 --nocapture`. CK verification covers descriptor endpoints only. Internal gaps, pointing evaluation, STK parity and a Lean proof of the full algorithm remain open.
- The release build passed 93 library tests and six clock integration tests, including the two external replays.
- Recompiled `formal/TimeProofs.lean` and ran `formal/Audit.lean` at the time revision above with Lean 4.37.1 and mathlib4 `58f6e1abecd1dd1ec62c854c5c1d0aa266502bcf`. The axiom audit passed for 47 distinct theorems across 19 algorithms. An independent Rust consumer used the host catalog to call the time 0.2.10 MCP handler. Queries for `implicit_et` and `sclk` returned one algorithm each. The latter referenced `sclk_segment`, `sclk_partition` and `sclk_radix`. The only argument was the algorithm ID. No projects or files were sent.

### P2cz · G2 and H4 binary PCK orientation

- The [module plan](../../module-assembly.md) defines the API and units. Check the type-2 records and rotation direction before integrating the engine, CLI, read-only MCP and Skill. The geometry provider owns Chebyshev evaluation and matrix-to-quaternion conversion. The host selects files, classes and bases. Old fixture units require an explicit compatibility entry point.
- Pin `binary_pck_native.csv` and `binary_pck_type2.bpc` from the [GeoCalc 0.2.16 archive](https://github.com/spacelibres/STKCraft-Geocalc/tree/f256d21f62fcc419d6c34bc2ea94d46f6d2562bb/tests/golden) plus `moon_pa_de440_200625.bpc` listed in `tests/support/naif.rs`. The replay checks all three against independent digests. Set `STKCRAFT_GEOCALC_GOLDEN` to the archive directory and run `cargo test --release --offline --locked -p stkcraft-ephem --test binary_pck -- --ignored --nocapture`. The product includes neither the kernels nor the reference matrices.
- Rotate each unit axis with the returned quaternion and compare with the corresponding row of the archived base-to-class matrix. Sum the three instantaneous spins expressed in base coordinates and cross the result with each rotated axis to check all nine derivatives. Absolute differences must be below 10⁻¹¹ for matrix components and 10⁻¹⁴ per TDB second for derivatives. These regression thresholds apply only to the two files.
- The earlier reader rejected two of 114 epochs and the largest absolute component difference for the others was about 1.916. After correcting units and endpoints, multi-turn records for class 999001 still failed. Matching the geometry provider’s third-angle reduction passed all 107 class 31008 cases and seven class 999001 cases. Maximum absolute differences were below 8.882×10⁻¹⁶ for matrix components and 5.205×10⁻¹⁸ per TDB second for derivatives. This archival replay did not invoke CSPICE or measure STK parity.
- Ran release tests for the ephemeris library, spacecraft clocks and binary PCK with external cases enabled. All 95 + 6 + 1 tests passed. The engine also queried position and orientation using `de440s.bsp` and the lunar file. Full and summary listings and orientation queries agree on the verified digest. Replacing bytes in place prevents a subsequent read.
- A separate Cargo project opened the same files with `BinaryPck::from_verified_file` and started `stkcraft-cli mcp --read-only`. It obtained the ordered digest from `kernel.list` and supplied it to `kernel.orientation`. All three angles, three angle derivatives and four quaternion components matched by `f64::to_bits` at all 114 epochs. This comparison checks transport consistency. The matrix replay above provides the numerical reference.
- Rechecked local provider revision `498494ed9c005440aad57289e997fb25adad1ae8` via `cargo xtask lean --provider <reviewed-root>`. The axiom audit passed with Lean 4.7.0 and mathlib4 `a45ae63747140c1b2cbad9d46f518015c047047a`. The relevant results are `Stkcraft.perifocal_norm` for norm preservation by three rotations over the reals and `Stkcraft.rotation_quaternion` for the four diagonal expressions of a unit quaternion and a nonzero largest candidate. The audit does not prove file data, Chebyshev evaluation, turn reduction, floating-point error bounds or the end-to-end orientation algorithm. The catalog retains `certified=false`.

### P2da · Elliptic orbits and rotations for H4 and G2

- Following the [assembly plan](../../module-assembly.md), reproduce the discrepancy between the TLE shortcut and two-body propagation before sharing arithmetic across the planetary fit, nominal attitudes and binary PCK. Retain the specialized SGP4 and SDP4 models and independent JPL fit coefficients. The project format is unchanged. Recompute earlier two-body diagnostics from the original inputs.
- Ran `cargo test --release --offline --locked -p stkcraft-astro -p stkcraft-frames -p stkcraft-ephem -p stkcraft-scenario --lib -- --nocapture`. Respectively 47, 43, 89 and 84 tests passed. Nine ephemeris tests required external data. A 64-step bisection independently evaluated synthetic planar orbits for six eccentricities and twelve mean anomalies. The largest position difference divided by the semimajor axis was about 1.88944 in the earlier implementation at e=0.9999 and M=1°. The new maximum was below 1.721×10⁻¹⁵ against a 2×10⁻¹² limit. A large finite time initially passed validation. Regression checks now reject phases that have lost fractional turns.
- Reused the fit coefficients with independent bisection and a basis constructed by cross products. Six epochs for each of eight targets included the valid date boundaries. Maximum normalized position difference was below 1.231×10⁻¹⁵ against a 5×10⁻¹⁴ limit. This checks evaluation only. Coefficient quality and physical accuracy require separate evidence.
- Prepare external data as in P2cy and P2cz. Ran `cargo test --release --locked --offline -p stkcraft-ephem --lib --test attitude --test planet_fit --test binary_pck --test spacecraft_clock -- --include-ignored --nocapture`. All 98 + 3 + 1 + 1 + 6 tests passed, including the 89 above. With verified `de440s.bsp`, compared geometric positions of seven planetary system barycenters relative to the Earth-Moon barycenter using [NAIF IDs](https://naif.jpl.nasa.gov/pub/naif/toolkit_docs/C/req/naif_ids.html). Sampled J2000 TT and two 25-Julian-year steps on either side. SPK queries used the existing single-sine TT to TDB approximation. A one-degree threshold only screens for gross direction errors. Among 35 samples, the largest vector difference and angle both occurred for Saturn at J2000, about 3,848,172 km and 0.00277203 rad. The largest Earth to Earth-Moon barycenter offset at those five epochs was about 4,890 km. This comparison cannot establish observational accuracy, bounds across the full date range or STK parity.
- A separate Cargo project saved the built-in scenario and started `stkcraft-cli mcp --read-only --project <sample>`. It checked module discovery, then compared periods and semimajor axes from `object.list` for two TLE objects with the public Rust results bit for bit. Sampling each object every minute from 720 minutes before to 720 minutes after its TLE epoch gave 2,882 TEME vectors identical to the two-body state by component bits.
- Repeated `cargo xtask lean --provider <reviewed-root>` at the P2cz provider revision. The axiom audit passed. Relevant results cover real root uniqueness, bracketing and residual bounds in `Stkcraft.kepler_solution`, perifocal radius, angular momentum and energy in `Stkcraft.elliptic_state` and rotation norm preservation in `Stkcraft.perifocal_norm`. The complete floating-point solver, TLE conversion and planetary model remain unproved.
- The Sun and Moon use a common obliquity-of-date conversion. Regression tests check diagnostics from both callers and the frame transform on success and failure.

### P2db · Shared zonal terms and H4 replay

- Following the [assembly plan](../../module-assembly.md), save a P2da baseline and reproduce duplicate element conversion, nonfinite precession, acceptance of nonfinite velocities by the degree-two force and missing formula scopes in mission states and MCP. After the fix, 52 tests passed with `cargo test --release --offline --locked -p stkcraft-astro --lib -- --nocapture`. Three targeted engine and MCP tests passed.
- Evaluated 18 sets of secular terms separately using semimajor axis, eccentricity and squared sine of inclination from MIT 12.540, lecture 5, slide 14. Cases include critical, polar and retrograde inclinations. The largest absolute component difference for the three rates was below 2.648×10⁻²³ rad/s against 10⁻¹⁸ rad/s. At four exterior positions a five-point central difference of the potential with step 10⁻⁴ times radius gave acceleration vector differences below 7.497×10⁻¹⁵ km/s² against 5×10⁻¹³ km/s².
- With only central gravity and J2 enabled, a circular equatorial orbit has ω² = μ(1 + 1.5 J2 (R/r)²)/r³. Tested radii of 7,000, 26,560 and 42,164 km. For 256, 512 and 1,024 RK4 steps per revolution, sampled each quarter turn forwards and backwards through one revolution. Divided position and velocity differences by r and rω respectively. Halving the step reduced the larger normalized error by a factor of at least ten. Both stayed below 2.124×10⁻¹⁰ at 1,024 steps against a 10⁻⁹ limit. This test covers only these synthetic orbits under a static axisymmetric model.
- An independent Rust client compared `propagate` on P2da and the current build. For two sample TLEs it evaluated 0, ±5, ±30 and ±120 min from each element epoch with J2, truncated J4 and default HPOP with gravity degrees 0, 2, 4 and 8. Of these 84 states only HPOP degree 2 changed numerically. Maximum position and velocity vector differences were below 3.273×10⁻¹¹ km and 2.447×10⁻¹⁴ km/s against regression tolerances of 10⁻⁷ km and 10⁻¹⁰ km/s. This does not establish physical accuracy.
- Saved each of the six configurations and opened it through read-only MCP. For each object queried `object.state` at 0, 30 and 120 TAI minutes from scenario epoch and checked formula identity, digest length and scope. All 36 TEME position and velocity vectors matched Rust `Scenario::object_state` by component bits.
- Retained the independent provider's `Stkcraft.j2_inclination` for critical inclination cancellation and node reversal and `Stkcraft.zonal_vertical` for the algebraic vertical term at the equator. The full potential gradient, truncated J4, secular validity and floating-point integration remain unproved. Formula sources and proof digests are unchanged. The original `j2_secular_rates` has no separate DEBUG event. The host traces inputs, results or errors and rejects overflow at the `zonal_rates` call boundary.

### P2dc · Revision consistency for I1 and I2

- Following the [assembly plan](../../module-assembly.md), verify project authorization in private deliverables only. The public repository records cross-host behavior and acceptance criteria. Tested owner reads, account isolation, deletion, logout and stale revisions with temporary accounts and projects. Obtain fresh download links from the project page. Project format unchanged.
- Saved one project repeatedly in the local workspace. Previously the fourth revision failed to open with status 429. After the fix six successive revisions returned the corresponding project names. Reopening the same revision kept its session and switching revisions created a new compute session. Requests from obsolete views returned 409. Opening additional distinct projects confirmed the existing concurrency limit still applied.
- These are local Rust integration results. Website deployment, real cross-device sessions, full interaction on every host and offline recovery have not been accepted. H5 and H6 prerequisites remain in force.

### P2dd · Cross-repository delivery list

- H3 had no downstream consumer. The original checker accepted this table and failed the new regression. H4 now requires H3 directly. H6 is the sole endpoint and each prerequisite must precede its consumer. These rules detect disconnected work without another dependency table.
- `cargo xtask assembly` reads the bilingual [assembly table](../../module-assembly.md) and module directory. Checked export, mismatched revisions and structure, missing prerequisites, failed writes and traces. The tool rejected `--write` with empty stdout. An independent Cargo test consumed the tool output from a different directory, compared the bytes and traversed dependencies back from H6. It reached all 18 items, six for the host and two for each domain. Each item had a deliverable and status in both languages.
- Counts describe plan coverage only. Translation meaning, scientific acceptance and live authorization require separate review.

### P2de · One near-Earth and deep-space SGP4 path for H4

Following the [assembly plan](../../module-assembly.md), consolidate WGS-72 initialization, drag and TEME state evaluation. References are [Vallado et al., AIAA 2006-6753 Rev 3](https://celestrak.org/publications/AIAA/2006-6753/AIAA-2006-6753-Rev3.pdf) and [Spacetrack Report #3](https://celestrak.org/NORAD/documentation/spacetrk.pdf). The old dispatcher used the raw period before an internal check on the recovered period. Zero eccentricity suppressed half-day resonance. Fractional steps could use zero or stale derivatives. Select once using recovered mean motion, test resonance with epoch eccentricity and evaluate derivatives at the start of each remaining step.

- Five new regressions failed on `f3007f2`. They cover forward 24208, backward 09998, half-day 09880, the 225-minute boundary and excessive resonance work. Additional tests cover repeated and unordered queries, nonfinite inputs, error paths and DEBUG redaction. Some existing inner helpers still lack individual traces.
- Keep both public data files outside the repository under the directory specified by `STKCRAFT_VALLADO_DIR`. Preserve original bytes and line endings. Run `cargo test --locked --offline -p stkcraft-astro --test vallado -- --ignored --nocapture`. Repeat with `--release` after `test`. Default CI runs fixed endpoints. Full replay requires explicit invocation.

- [SGP4-VER.TLE](https://github.com/CelesTrak/fundamentals-of-astrodynamics/blob/6ffa459bebac06ab65a19a46ed140905ee210425/datalib/SGP4-VER.TLE) · SHA-256 `034f655fb7afffac65edc8c4a8b1a50b28cfa3e0b588d23f8e5989e8994d4bcc`
- [tforverf.out](https://github.com/CelesTrak/fundamentals-of-astrodynamics/blob/6ffa459bebac06ab65a19a46ed140905ee210425/software/fortran/SGP4/tforverf.out) · SHA-256 `2bd92ec78e9465cb7d407108d34b5d737383ffcb73955122cc94a7602df367fc`

The test verifies both digests before accepting verification TLEs with deliberately invalid checksums. Read column 63 of line 1 per the [CelesTrak format](https://celestrak.org/NORAD/documentation/tle-fmt.php). An independent Rust caller reproduced ordinary SGP4 returning coordinates for type 4. Following the [SGP4-XP type convention](https://help.agi.com/STKComponents/html/T_AGI_Foundation_Propagators_TwoLineElementSet.htm), the test requires initialization to reject this input. A synthetic case with a valid checksum exercises the near-Earth path. XP is excluded from the counts below. There are 33 reference groups for 32 distinct numbers, with 20413 appearing twice. The 33334 error case repeats all six components of the preceding 33333 row at 20 minutes. Require an error separately and exclude this row from valid states. Each remaining row must meet the existing absolute limits of 1e-4 km and 1e-7 km/s on every position and velocity component.

| WGS-72 branch | Valid states | Passed before | Passed after | Bitwise unchanged |
|---|---:|---:|---:|---:|
| Near Earth | 158 | 158 | 158 | 158 |
| Deep space without resonance | 215 | 20 | 215 | 0 |
| Synchronous resonance | 168 | 17 | 168 | 0 |
| Half-day resonance | 125 | 0 | 125 | 0 |
| Total | 666 | 195 | 666 | 158 |

Both debug and release builds had maximum absolute component differences of 5.670154e-8 km and 4.997007e-10 km/s (rounded). An independent Cargo project compared the two revisions and checked the reusable model against `propagate` row by row. Read-only MCP verified all six components and the formula digest for 24208 at 120 minutes. An independent consumer traversed all 18 deliverables from H6.

The project format is unchanged. Recompute historical deep-space states and dependent events and reports. Agreement with this reference set does not establish prediction error or STK parity. For 0 ≤ e < 1 and a > 0, `Stkcraft.init_denominator` establishes only a²(√(1−e²))³ > 0. The full propagation algorithm and floating-point implementation remain unproved. I1 and full project replay are still pending for H4.

### P2df · H4 propagation settings and readback

- Three discrepancies reproduced on `cfbe53f`. The sidebar supplied degree 8 and 60 seconds while the command used degree 4 and 10 seconds. Scenario metadata returned null for omitted HPOP options. Library and project identifiers differed for two-body propagation.
- Centralized settings per the [assembly plan](../../module-assembly.md). Checked aliases, required and unknown fields, rollback, diagnostics and old optional fields. Project steps range from 0.1 to 3,600 seconds. Direct numerical trials retain finite positive steps and a step budget. Rechecked the sub-millisecond RKF45 remainder. Force and integration formulas are unchanged.
- An independent Cargo project verified byte-identical serialization of the P2db fixture. It paired RK4 at 10 seconds and RKF45 at 60.125 seconds with degrees 0, 2, 4 and 8. Two other cases used omitted settings and the original fixture. Read-only MCP opened each project and checked both readback tools. For two satellites at 0, 30 and 120 minutes from the scenario epoch, all six components of 60 TEME states matched Rust bit for bit. Input files remained byte-identical.
- Offscreen Vulkan renders of the Chinese dark and English light panels checked implicit defaults and explicit degree 8 at 60 seconds. A separate test checked 60.125-second display precision. These checks cover interface consistency only. Prediction accuracy, whole-algorithm proofs, online authorization and STK parity remain unverified.

### P2dg · F2 and component review

- After [provider PR #1](https://github.com/spacelibres/STKCraft-MathLib4/pull/1) merged, all eight upstream Git blobs matched their host copies. Commit `cf841edb12702c8d241a9db3d9aba8d2e0538102` supplies data to the verifier alone. Removed the duplicate host sources. Independently checked digest `0f8676560e56509fe2c27192c164180d52b19ecf91fe0420b7822e1d0aeb359d` and compared claim scopes, axioms and outstanding obligations.
- The old catalog lacked a proof version and the layer gate rejected the verifier. Tests restrict the dependency to the verifier, rejecting aliases, alternate sources, version ranges, target-specific edges and runtime imports. Tests reject stale bilingual versions, lockfile drift, a changed digest and altered claims. Time and geometry revisions come from the respective Cargo package provenance. Service authorization remains separate.
- The upstream check uses Rust 1.101.0. Explicit branches preserve the original domains and division order for direction normalization and polar longitude rates. Lean 4.7.0 rechecked 48 scoped propositions and six output certificates. Only 20 Rust input digests changed in the evidence records. Theorems and axioms are unchanged.
- Reproduced a report overwriting a changed host input through a hard link in a detached project. Native file identity checks now reject synchronous and queued output while allowing unrelated files with identical contents. Added function diagnostics to four deep-space helpers, tested rejected inputs and TLE privacy and repeated P2de's 666-state checks in debug and release. No STK oracle measurement.

### P2dh · H4 Earth-fixed truncated attraction and model revision

- The previous index put degrees 2 through 8 zonals into the sectorial column, which the sectorial terms overwrote. Derivatives mixed latitude with sine of latitude. Longitude was evaluated in TEME. Before the fix the independent regression gave a maximum difference of 2.45054×10⁻⁵ km/s² over 24 comparisons.
- [ICGEM EGM96](https://icgem.gfz.de/getmodel/gfc/971b0a3b49a497910aad23cd85e066d4cd9af0aeafe7ce6301a696bed8570be3/EGM96.gfc) supplies tide-free static terms, GM 398600.4415 km³/s² and radius 6378.1363 km. The [format, page 2](https://icgem.gfz.de/docs/ICGEM-Format-2023.pdf) defaults to full normalization. Use [potential and normalization equations 14 and 15](https://icgem.gfz.de/docs/GlobalModelsEncyclopedia.pdf). Retain all 42 coefficient pairs for degrees 2 through 8. Include degree zero once. Add no separate J2, centrifugal acceleration or time-dependent tides. Reject trial radii below the reference radius.
- For radial unit vector u, combine latitude polynomials with powers of (u.x + i u.y). For each degree function F with directional-coordinate gradient G, the tangential contribution is G − u(u·G) and the radial contribution is −(n+1)Fu. No longitude is required at a pole. Lean 4.7.0 with pinned mathlib4 checked `Stkcraft.module_harmonic` and its axioms. Given inverse-radius and angular derivatives, the result covers the projection and radial power derivative for one term. Coefficients, recurrence, floating point and integration remain unproved.
- Set `STKCRAFT_EGM96_GFC` to the pinned original and run `cargo test -p stkcraft-astro --lib egm96 -- --include-ignored --nocapture`. Both debug and `--release` verified the file, subset and a five-point difference of a separate Rodrigues polynomial potential. Degrees 4 and 8 at two epochs over the equator, both poles, a near-polar point and two oblique points gave 24 comparisons. Maximum difference after correction was below 4.96982×10⁻¹⁴ km/s² in both builds. This checks numerical consistency only.
- RK4 and RKF45 resolve each trial's orientation and abort on failure. With `STKCRAFT_IERS_A` run `cargo test -p stkcraft-engine --lib daily_eop_harmonics -- --ignored`. Verified forward and backward TEME support and a detached EOP binding. Repeated the P2df independent Rust client replay. All 60 states matched MCP bit for bit. Changed model digests invalidate previous trajectory and atmospheric replay identities. No STK comparison was measured.
- A sensor tracking regression reproduced a missing first 59.5 seconds in an access report's EOP support. Include the target force arc alongside the endpoint arcs. An external Rust project separately integrated Vanguard 00005 for ±600 s using gravity only, zero EOP, the same two-body initialization and frame transforms, potential differences and one-second RK4. Both degrees converged with 20, 10 and 5 s steps in each direction. The largest position difference at 5 s was about 3.94×10⁻⁸ km. Initial state and frame transforms were shared.

### P2di · H4 lunar and solar gravity, radiation pressure and Earth orientation

2026-12-28 · 0.1.116 integration branch · [Input revisions](../../module-assembly.md)

- Sources include [DE440](https://ssd.jpl.nasa.gov/doc/Park.2021.AJ.DE440.pdf) · [NAIF GM](https://naif.jpl.nasa.gov/pub/naif/generic_kernels/pck/gm_de440.tpc) · [IAU 2006 B3](https://www.iau.org/static/resolutions/IAU2006_Resol3.pdf) · [Klioner, p. 30](https://adams.dm.unipi.it/~mercury/MORE3/feb17/Klioner/klioner.pdf#page=30) · [IAU 2015 B3](https://www.iau.org/static/resolutions/IAU2015_English.pdf) · [JPL](https://ssd.jpl.nasa.gov/astro_par.html) · [Montenbruck & Gill, ch. 3](https://doi.org/10.1007/978-3-642-58351-3) · [STK HPOP SRP](https://help.agi.com/stk/content/hpop/hpopSRP.htm). The STK reference establishes feature semantics only. No STK comparison has been measured.
- Previous stages mixed ICRF and TEME, omitted range scaling and used a binary eclipse. The mission engine requires verified DE440s and active naif0012.tls. The time library resolves ET at every TAI stage. The ephemeris library uses GeoCalc records for simultaneous geometric Sun and Moon positions relative to Earth. Scale lengths and GM by (1−L_G)/(1−L_B) for the TT-rate approximation. Rotate into TEME at the trial epoch. Integration still treats TEME as inertial and omits a full relativistic coordinate transformation.
- With body position R and spacecraft position r, set u = |R−r|/|R| and q = r·(r−2R)/|R|². Use −q(1+u+u²)/(1+u) to reduce cancellation. Pressure acts away from the Sun. Divide nominal 1361 W/m² by light speed, apply inverse-square range scaling, reflectivity, area per mass and visibility, then convert m/s² to km/s². Use planar apparent disc overlap and a spherical Earth of WGS84 equatorial radius. Omit lunar occultation, limb darkening, refraction, light time and aberration.
- Lean 4.7.0 and pinned mathlib4 audited `Stkcraft.module_lunisolar` for the differential attraction algebra and pressure scaling at positive ranges. Shadows, parameters, transformations, integration and floating-point errors remain unproved. Check model identity, input digests and trajectory replays separately.
- Run `cargo test -p stkcraft-astro -p stkcraft-engine --lib lunisolar -- --include-ignored --nocapture`. Check three source digests, two GM values, missing kernels, blocked disclosure, sensor and satellite agreement in both directions, equal discs, total and annular eclipses and 1001 penumbra samples. At fixed positions, gravitational and pressure acceleration differences were 3.69×10⁻²⁰ and 1.12×10⁻²³ km/s² with shared analytic preview inputs. These check numerical consistency only.
- Reproduced `used=false` with low-degree drag and a bound daily table. All project drag now uses scenario orientation. Set the previously specified `STKCRAFT_IERS_A` and `STKCRAFT_ISS_OEM_XML`. All six `cargo test -p stkcraft-engine --lib daily_eop_ -- --ignored` checks passed. The legacy exponential density profile is retained for compatibility.
- A separate Rust client in release mode integrated Vanguard 00005 from the two-body initial state using central attraction, lunar and solar gravity and solar pressure. RK4 steps were 1 s over ±3600 s. It shared initialization, the ephemeris reader, clock and frame transforms. The reference subtracted barycentric states, used direct pulls and sector/chord overlap and advanced position independently. Stages included 21238 in full light, 7494 in umbra and 68 in penumbra. Maximum endpoint differences were below 4.41×10⁻¹¹ km and 1.99×10⁻¹⁴ km/s. These do not estimate real orbit accuracy. Reproduce with `cargo test --release -p stkcraft-astro --test lunisolar -- --ignored --nocapture`.

### P2dj · H1 component versions and provenance

2026-12-28 · 0.1.116 integration branch

- Changing the same revision in both translated plans previously allowed an unreviewed export. Match both plans to the reviewed records in `stkcraft-modules`. Validate registry source, versions, archive digests and proof source. Reject mismatched commits, prerelease suffixes and digests before emitting output.
- Checked packaged `.cargo_vcs_info.json` and archive SHA-256 for [time 0.2.10](https://github.com/spacelibres/STKCraft-time/blob/6bf24b632d9e8889a73df5fca00e5ee97fa6dd06/CHANGELOG.md) and [GeoCalc 0.2.16](https://github.com/spacelibres/STKCraft-Geocalc/blob/f256d21f62fcc419d6c34bc2ea94d46f6d2562bb/CHANGELOG.md) against the lockfile and release commits. [SpaceEnv 0.1.65](https://github.com/spacelibres/STKCraft-SpaceEnv/blob/3598e1e0c0ab8f4e7b79a3b7e34ae9b3c6c11902/CHANGELOG.md) identifies a reviewed interface only. [MathLib4 0.1.0](https://github.com/spacelibres/STKCraft-MathLib4/blob/cf841edb12702c8d241a9db3d9aba8d2e0538102/CHANGELOG.md) retains both Git and evidence bundle checks.
- [Space safety 0.1.237](https://github.com/spacelibres/spacesafety/blob/b14487f4d30f15d6d4ac223ffbe1abc20d1ca9b5/CHANGELOG.md) updates the repository reference only. Verified its tag, both manifests and changelog sequence from 0.1.218 through 0.1.237. No code imported, service executed or states or covariances sent. The deployed version remains null. Check the private identity service version and changelog within its private repository only.
- Run `cargo test -p xtask module_assembly` and `cargo xtask assembly`. Compare the five public entries with read-only `knowledge.status`. Export works offline and supplies changelog links for human review. On upgrade, inspect the exact revisions and parameter sources, recheck the original packages and repeat model comparisons. Preserve the previous verified input set for rollback.

### P2dk · H1 and H2 bilingual history and plan identity

2026-12-28 · 0.1.116 integration branch

- Rewrote English validation text against an isolated Git tree and changed both plans to the same unrecorded revision. The earlier checks accepted both cases. Run `cargo test -p xtask -- module_assembly versioning::` for missing, duplicate, skipped or overwritten entries, candidate order, line endings, dates and all four review sections.
- Before committing, compare with fetched main under the [version policy](../../versioning-and-changelog.md). Export the [assembly plan](../../module-assembly.md), check both changelog SHA-256 values and compare with read-only MCP `knowledge.status.assembly`. Record workspace version, plan revision and Git commit separately. Retain the input project and initial conditions. Restore the corresponding plan, logs, component pins and lockfile together by commit for rollback.
- This change covers provenance only. Models, physical parameters, proof scope and service permissions are unchanged. Review source publications, standards, observations and independent experiments separately.

### P2dl · E2 historical solar and geomagnetic drivers

2026-12-28 · 0.1.116 integration branch

- Apply the [NASA CCMC NRLMSIS 00 input definitions](https://ccmc.gsfc.nasa.gov/models/NRLMSIS~00/), [three-hour history convention](https://www.mathworks.com/help/pdf_doc/aeroblks/aeroblks.pdf#page=1501), [NOAA index description](https://www.ngdc.noaa.gov/stp/GEOMAG/kp_ap.html) and [USNO definition of apparent solar time](https://aa.usno.navy.mil/faq/eqtime). Distinguish daily and three-hour inputs as in the [STK HPOP drag options](https://help.agi.com/stkEngineOnUNIX/Content/hpop/hpopDrag.htm). Spline interpolation and measured STK comparisons remain open.
- [GFZ Potsdam web service](https://kp.gfz.de/en/data), `start=2000-05-16T00:00:00Z` / `end=2000-08-08T23:59:59Z`. Request `status=def` on the magnetic series. Retain original bytes at the host. Check the [sources and attribution](../../../../ATTRIBUTION.md) before supplying the local files. Upstream revisions may change the bytes. Never refresh pins automatically.

| GFZ | SHA-256 | Rust |
|---|---|---|
| [Fobs](https://kp.gfz.de/app/json/?start=2000-05-16T00:00:00Z&end=2000-08-08T23:59:59Z&index=Fobs) | `12763678ff88d26aeb02f06bde6167ec5852cb4b6e7d2386ee2dde5fb6b5fb61` | `STKCRAFT_GFZ_FOBS` |
| [Ap](https://kp.gfz.de/app/json/?start=2000-05-16T00:00:00Z&end=2000-08-08T23:59:59Z&index=Ap&status=def) | `d3d4211ef17177d6a94e354041874d8c7603d0f8a7ea6ae042ee66faa687bd29` | `STKCRAFT_GFZ_DAILY` |
| [ap](https://kp.gfz.de/app/json/?start=2000-05-16T00:00:00Z&end=2000-08-08T23:59:59Z&index=ap&status=def) | `30c4344caad120b528baad662cc26d3201cdfeb195e2077c13af48c8872fed58` | `STKCRAFT_GFZ_THREE` |

- Reuse the P2cf executable and Earth orientation file. Set the analysis start and epoch explicitly to 2000-06-27 18:50:19.733568 UTC. Run `cargo test --locked -p stkcraft-engine --test spaceenv_mcp -- gfz_vanguard --ignored --nocapture`. The test estimates hour angle using [USNO approximate solar right ascension](https://aa.usno.navy.mil/faq/sun_approx) and GAST from the frame layer. Production callers supply a simultaneous apparent hour angle with provenance. The public Vanguard 00005 case uses default drag settings without spacecraft calibration.
- An independent Rust caller checked the beginning and final nanosecond of 40 three-hour bins over five days by consecutive index. A second snapshot from 2026-09-27 to 12-20 contained definitive daily Ap only through 10-31. Both modes returned `MissingDailyAp` for 11-08. This coverage limit belongs to that snapshot.
- Vanguard used 177.4 sfu on the previous day. The centered reference mean from integer tenths was 153742/810 sfu. The history vector was [18, 15, 15, 22, 9, 39.25, 11.875]. Four calls were reviewed for each 10 s RK4 run and both states and digests replayed offline. Initial daily and history GTD7D model outputs were about 1.16102514×10⁻¹⁴ and 1.17474702×10⁻¹⁴ kg/m³. Density accuracy was not measured. The Lean audit of `Stkcraft.module_gfz` covers bins, window bounds, mean and hour-angle periodicity identities only. Input correctness, floating-point implementation and propagation remain unproved.

### P2dm · H1 / H2 offline provider evidence review

2026-12-28 · 0.1.116 integration branch

- The previous export only linked provider logs. Both new MCP and assembly regressions failed on that build. The public directory in `stkcraft-modules` now supplies raw upstream changelog SHA-256 values to the plan and read-only `knowledge.status`.
- Prepare the eight files listed in the [assembly standard](../../module-assembly.md). Run `cargo xtask assembly --verify <directory>` from a trusted checkout. Compare the first release heading and exact bytes of the five logs at P2dj commits, the locked time and geometry Cargo archives and the scoped bundle against host evidence. Never derive a new trust anchor from the candidate input alone.
- Run `cargo test -p xtask -- module_assembly` for synthetic omissions, malformed headings and inconsistent records. A separate Rust caller removed, changed one byte and truncated copies of each real input in turn. All 24 cases failed with empty stdout and no test directory name in diagnostics. Restoring the inputs reproduced the original output byte for byte.
- Review the new commit, parameter provenance, packaged VCS identity and independent scientific tests before updating pins. Roll back the P2dj version set and the eight corresponding inputs together. Offline results do not establish remote branch state, deployed service versions, numerical accuracy or whole-algorithm correctness.

### P2dn · H5 project query contract

2026-12-28 · 0.1.116 integration branch

- Reproduce the missing MCP task admission class using input deeper than the compute bound. Check inline and task replies for all four methods before adding any new client coverage.
- Keep one project query set in the compute API. Test the server handshake and read-only MCP schemas against the engine. Bind a client to this revision before replay. Do not mark H5 complete until the live prerequisites in the [assembly plan](../../module-assembly.md) are met.

### P2do · H4 and H5 detached planetary inputs

2026-12-28 · 0.1.116 integration branch

- Keep model pins and host-only provisioning separate from persisted data. Check invalid paths and altered catalog selections before reading the kernel pair. Exercise the snapshot and DEBUG contracts with `cargo test -p stkcraft-engine --lib managed::tests::project_base -- --include-ignored`.
- Reuse the P1b files and tolerances. Run `cargo test -p stkcraft-ephem --lib de440s_matches_published_earth_barycentric_components -- --ignored --nocapture` and `cargo test -p stkcraft-cli --test managed_naif -- --include-ignored --nocapture`. Independent reference values come solely from the pinned original testpo.440. Ephemeris, detached project and CLI/MCP comparisons to 11 position and 15 velocity components from JPL testpo.440 gave maxima of 1.4901161193847656e-8 km and 7.105427357601002e-15 km per TDB second.

### P2dp · F2 and S1 covariance elimination

2026-12-28 · 0.1.116 assembly branch

- Pin [STKCraft-MathLib4 0.1.1](https://github.com/spacelibres/STKCraft-MathLib4/tree/e1a4b584b1a3bfc5e78fefa74dfecea1112cb384). Verify the signed integer recurrence including singular blocks against real quadratic form nonnegativity. Keep all implementation obligations visible.
- `cargo xtask lean --export-bundle <file>` · SHA-256 `96070fe37f9f1467240c40e6a509133aea3de480cf7071017180c6278bcf2c7b` · `cargo xtask mathlib --check-bundle <file> <sha256>` · `cargo test -p stkcraft-mcp --lib read_only_module_discovery_matches_engine_and_skill`

### P2dq · F2 and S1 binary64 scaling

2026-12-28 · 0.1.116 assembly branch

- Pin [STKCraft-MathLib4 0.1.2](https://github.com/spacelibres/STKCraft-MathLib4/tree/5fb0b1ec9463e378f720fd3db3ac329f340e6336). Use one decoder for covariance and both Kepler certificate paths. Check all exponent fields and both signs. Keep execution obligations visible.
- `cargo test -p stkcraft-mathlib --test binary64 --test covariance` · `cargo xtask lean --export-bundle <file>` · SHA-256 `d2420011e8edc9500a4f885319c983ac9cf581a224d5736c492f34584323607b` · `cargo xtask mathlib --check-bundle <file> <sha256>`

### P2dr · P1b / S1 OPM field integrity

2026-12-28 · 0.1.116 assembly branch

- Validate KVN and XML through one Rust component. Reject incomplete and duplicate covariance fields and retain the explicit frame. Keep the safety service independent.
- `cargo test --locked -p stkcraft-formats --test opm_covariance` · `cargo test --locked -p stkcraft-mcp --lib read_only_module_discovery_matches_engine_and_skill` · `cargo xtask ci`

### P2ds · P1b / S1 exact OPM pair replay

2026-12-28 · 0.1.116 integration branch

- Check original source pins, independent object IDs, frames, exact epoch and state before one local review. Reuse the shared time and PSD checks. Keep the service independent.
- `cargo test --locked -p stkcraft-engine --lib safety::tests` · `cargo test --locked -p stkcraft-formats --test opm_covariance` · `cargo xtask ci`

### P2dt · G2 / H4 local directions and replay

2026-12-29 · 0.1.116 integration branch

- Reproduce scale dependence with equal ENU components. Route both vector types through the reviewed GeoCalc call. Check rate projections, undefined directions, stale pins, report metadata and read-only MCP. Audit the adapter and package identity with the three affected scoped claims.
- `cargo test --locked -p stkcraft-mathlib --lib common_enu` · `cargo test --locked -p stkcraft-engine --lib access_geometry_evidence` · `cargo xtask lean` · `cargo xtask ci`

### P2du · H4 access evidence and offline replay

2026-12-29 · 0.1.117

- Reproduce a self-consistent digest with contradictory probe counts and formula references using a fixed cone. Centralize probe references and TAI boundary metadata in the compute API. Use the same rules for engine output and replay. Check the read-only MCP and Skill guidance.
- Retain an independent original digest. Accept the original solve and reject missing, duplicated, reordered or stale references, invalid counters and overstated claims. No model or provider version changes.
- `cargo test --locked -p stkcraft-engine --lib access_replay_requires_the_exact_probed_formulas_after_rehash` · `cargo test --locked -p stkcraft-mcp --lib mcp_skill_metadata_and_workflow_match_the_exposed_tools` · `cargo xtask ci`

### P2dv · H4 / H5 search budget and probe accounting

2026-12-29 · 0.1.118

1. Mutate positive counters, budgets and line-of-sight metadata in fixed and adaptive results. Keep formula references and recompute each digest. Compare acceptance before and after the change.
2. Share search identities, limits, probe counts and visibility conventions across the engine and Rust consumers. Cover coincident probes, duplicate constraints, tracking and absent velocity directions. Check the Lean accounting result and update MCP and the Skill.
3. Verify clean Windows knowledge checkouts and pinned ephemeris records. Run bilingual version checks, CI, Lean and the private host locally. Independent safety service validation and publication remain separate.

### P2dw · F2 / S1 packed covariance and conic directions

1. Bind `stats.covariance.psd` to the 21 input words in [MathLib4 0.1.4](https://github.com/spacelibres/STKCraft-MathLib4/tree/e881b8924aec3cc1c742e98c86d4b066aaf4c665). Check all exponent fields, nonfinite rejection, signed zeros, singular blocks and both sides of the exact minor boundary. Keep the public Rust API and data format.
2. For `sensor.fov.conic`, review the real half-chord angle separately from the binary64 cross-product and atan2 implementation. Keep the published GeoCalc dependency. Rebuild all 48 bindings, compare the provider export byte for byte and check the MCP and Skill disclosures.
3. Compare the Rust and Lean decisions on 4,762 synthetic inputs. Encode each verdict (0 invalid, 1 non-PSD, 2 PSD) as one byte followed by the 21 little-endian u64 words in the order of `packed_words_distinguish_invalid_negative_and_semidefinite`. SHA-256 is `c875a1268b174dfb2790bf2a9380de5dd2d638a346dc7f3964f9373159e0305e`. These cases exercise execution without certifying statistical quality.

### P2dx · T2 / H4 Gregorian day numbering and UTC display

1. Route Gregorian day numbers through STKCraft-time. Compare the forward and reverse mappings with Chrono over 146,097 dates starting in year 1 and check both supported extremes. Reject invalid TLE ordinals at import and after edits.
2. Test the UTC display without parsing text as binary64. An independent Rust caller compared 0.1.119 and 0.1.120 for each integer nanosecond in [0, 172800) from 2000-01-01 00:00:00 UTC. Each format changed at 28,187 inputs. All new outputs satisfied the half-step bound and even ties. This sample covers two adjacent ticks only.
3. Audit `Stkcraft.module_julian` and the formula bindings, verify IERS data, propagation and event replay, and check MCP against the Skill. Require a new review for any calendar or leap policy change. STK equivalence remains unmeasured.

### P2dy · T2 / H4 Daily UT1 and polar motion

1. Check Bulletin A order and gaps before delegating UT1 to STKCraft-time. Share midnight indices and TAI weights with polar motion. Require explicit consent for any contributing forecast. Keep the numeric limits as host admission checks.
2. Validate all 16 combinations of polar and UT1 flags at endpoints and inside a positive leap day. Audit `Stkcraft.module_eop_support` and compare the MCP contract with the Skill.
3. Replay the pinned 20,031-day file against 0.1.120. Compare each midnight, the first and last interior nanoseconds and the midpoint. All 80,121 combined samples matched bitwise with permission. With forecasts disabled 1,488 were refused. The file covers 25 positive leaps. These checks measure reproduction only.

### P2dz · T2 / H4 TLE time adapter

1. Reproduce signed years with a correct checksum and rejection of day 000. Share the fixed-width parser, normalize the calendar date, preserve the input for checksums and use one conversion for propagation. Review MCP, Skill and the integer theorem together.
2. From an independent Rust consumer, enumerate years 1957–2056 and days 000–367 at ticks 0, 1, 2, 12345678, 49999999, 50000000, 78495062, 99999998 and 99999999. Compare against Chrono January 1 plus a day offset, decimal parsing and mission midnight plus integer nanoseconds. Of 329,625 valid labels, 280,179 matched TAI and 49,446 preceded the policy. Reject 1,575 invalid days. Check both adjacent binary64 values against general ordinal conversion for 560,358 edits.
3. Compare all 34 P2de input epochs with 0.1.121. Replay 666 published states. Separately compare equivalent day 000 and December 31 labels on synthetic edits. Neither reproduction nor the scoped proof measures STK parity.

### P2ea · G2 / F2 / H4 CK snapshots and direction geometry

1. Pin the original CK, spacecraft clock and required leap-second table. Reproduce the discrepancy between the two byte orders of the CK4 descriptors first. GeoCalc selects and evaluates native records. The host binds identities, clocks and resource limits. Large little-endian files retain block-verified descriptor reads.
2. Check the seven integer theorems and axioms from MathLib4 separately. Exercise changed source, missing, repeated or reordered reports and extra axioms. Keep the existing formula bundle. Recompute all host bindings affected by the new GeoCalc package.
3. From a separate Rust consumer, compare both byte orders of CK4, CK5 and CK6. Each order has 12, 64 and 16 descriptors respectively, 184 in total. Request each endpoint and midpoint with and without rates. Comparison with published 0.2.16 yielded 348 hits and 756 misses in 1,104 queries. Repeat at both endpoints of two Cassini descriptors and their adjacent representable ticks. The 24 queries yielded 20 hits and four misses.
4. In the archived CK4 through CK6 tables, 664 rows satisfy zero tolerance, a matching native frame and a valid clock. Of these, 373 hits matched bitwise and 291 misses agreed. Exclude 17,784 rows with nonzero tolerance, 9,104 with no matching instrument and native frame and 24 with negative ticks. These comparisons do not measure physical accuracy.
5. Use the checked separation for solar incidence and occultation. Share unit directions while preserving the inclusive aperture decision. Recheck extreme directions, adjacent binary64 slopes, event replays, stale evidence rejection, MCP and Skill. Full algorithms remain unproved.

### P2eb · G2 / F2 Quaternion evidence and the active evaluator

1. Bind each of the two CK inputs to its own digest, theorem order and axiom set. Reject substitutions before trusting audit output. Keep the scoped formula bundle separate.
2. Exercise the synthetic CK1 family (t, −t, t, −t) at t equal to the smallest positive binary64 value, 2⁻⁵¹³, 1/2 and the largest finite value. Only the unit case should return the exact q_stress matrix. The other three must report errors.
3. Verify the registry identity, MCP result, Skill and private runtime together. Require a published package and its own compatibility review before enabling any other policy.

### P2ec · G2 / T2 / H4 Native instrument pointing

1. Reproduce the missing CLI command and a false zero rate from the old five-integer fixture. Retain the distinction between recorded zero, unavailable rates, a miss and a numerical failure. Test immutability and path-free diagnostics.
2. Use the same Rust host to drive the checked evaluator from the library, CLI and two MCP protocol modes. Check missing and changed inputs, wrong frames, incomplete clocks, stale selection and forbidden file arguments. Keep project service permissions unchanged.
3. For Cassini, query both endpoints of two descriptors and their adjacent floating point ticks with and without rates. 20 hits and 4 misses agree between native Rust and MCP. This measures transport fidelity.
4. Compare CK4, CK5 and CK6 with the pinned GeoCalc tables in `pointing_corpus.rs`. Exact hits by type are 103, 236 and 34. Matching misses are 97, 148 and 46. Exclude 17,784 nonzero tolerances and 9,104 unavailable instrument/frame pairs. Verify rejection of 24 negative ticks separately. No whole-algorithm or STK claim.
5. For the separate five-integer legacy fixture, check a stationary attitude and a quarter turn about Z with both signs of the final quaternion. Compare the rotated X direction at five times per case. Before the fix, 8 samples were rejected and 3 followed the wrong arc. All 20 now agree within the test threshold of 16 binary64 epsilons per component. Also reject duplicate, reversed and nonfinite time tags and an overflowing interpolation interval. This test threshold is not a physical error bound.

### P2ed · G2 / T2 / F2 / H4 Clock tolerance and inertial axes

1. Reproduce the missing tolerance parameter and the dependence of an attitude query on a previous rates-only query with two overlapping CK1 segments. Check both signs of the time shift, adjacent tolerances, mixed native axes, unsupported conversions and missing clock support.
2. Keep CK selection and frame conversion in GeoCalc. Validate the original and matched clocks through the bound time provider. Use separate readers for instruments mixing records with and without rates. Exercise Rust, CLI, MCP and the restricted project catalog.
3. Exercise all 27,576 pinned CK4–6 rows. Hits by type are 1,258, 12,672 and 3,846. Misses are 622, 6,400 and 2,586. Reject all 192 negative requests. Among nonnegative requests, 25,280 request different axes. Among hits, 3,264 select a different tick. These subsets overlap. Compare matched tick, matrix and requested rates bitwise, and convert the matched clock to ET.
4. Preserve the difference flag for 48 CK5 hits. Check the two integer witnesses and the remaining five clock theorems with pinned MathLib4 0.1.7. Physical accuracy, general binary64 behavior and STK parity remain unverified.

### P2ee · T2 / G2 / F2 / H4 Absolute ET and timeline replay

1. Keep the host selection and v2 source pins. Add an exclusive TDB epoch input. Resolve continuous ticks through the time provider. Use the same GeoCalc reader as the tick request. Check both epochs against the original ET using the common integer unit before reporting rounded signed offsets.
2. Exercise a positive clock jump, a rate change, fractional ticks, absence of coverage and a shift of 1 + 2⁻⁵⁵ seconds that rounds to one second. Check every axiom list in MathLib4 0.1.8. The five additional results exclude decoding and full floating-point correctness.
3. Replay the same MRO and JUICE data as P2cy. Compare all 10,871 forward and inverse values by bits. For Cassini use the two descriptor pairs and adjacent ET values, with and without rates at zero and one tick of tolerance. The 48 in-limit queries yield 46 hits and two misses. A one-step reduction of each positive measured limit rejects 32 queries. These limits are test inputs only.
4. Compare the seven P2az timeline replays for the two host versions against the separately pinned archives. Preserve every original pin. Each new reply hash matches 0.1.126. Accept the additional geometric provenance only at the track access geometry path and only for the registered GeoCalc record. Keep duration, sequence, source checks, original ticks and MCP byte checks. Reject changed models and numeric results.

### P2ef · T2 / G2 / F2 / H4 · Replay checks

1. Reproduce a tick excess hidden by rounded subtraction and an ET collision of adjacent ticks before changing the host.
2. Use the existing exact distance test. Keep the original time domain, source digest, frame, rates and both applicable limits. An unavailable inverse must preserve the native result.
3. Replay the pinned CK4–6 queries in both domains, including misses. Verify read-only MCP from CLI output, the shared catalog, a separate Rust client and the private host pairing.

### P2eg · G2 / H4 · Replay integrity

1. Reverse the two interleaved time domains per instrument on new readers. Preserve native rates and original reference files.
2. Repeat with two fresh readers in lockstep. Compare every accepted output byte for byte and require stale_analysis for every observed change. Test missing results, malformed pins and changed limits.
3. Recheck the private project allowlist, both web builds and the shared Skill. No new project or file access.

### P2eh · G2 / F2 / H4 · CK history assumptions

1. Freeze CK6 gap and overlapping CK1 regressions. Compare native order and fresh-reader behavior separately with identical input bytes.
2. Check eight scoped reports and exact axiom sets from the new artifact. Require the reviewed digest in assembly, MCP and private project catalogs.
3. Preserve the published reader and the result pin until an independent-mode package is available and approved for the host.

### P2ei · G2 / H4 / F2 · Text PCK constants

1. Reproduce misclassification by comments, empty data, invalid high-priority overrides and truncated radii. Make the ephemeris reader the only authority on assignments, GM and axes.
2. Pin ordered inputs at process startup. Use the existing command for read-only MCP. Resolve GM and radii separately, reject stale sets and omit paths. Leave project permissions unchanged.
3. Apply the existing ordered-search lemmas to both lookups. Compare the complete synthetic precedence matrix and pinned originals. Recheck the private host pairing and the shared catalog.

### P2ej · H4 / I2 · Project tool scope

1. Reproduce generic local tools entering the selected project catalog. Intersect the existing project list and explicit knowledge tools with read-only commands.
2. Check the exact tool set, inline calls, tasks and protocol renegotiation. Preserve local behavior and verify project revision and web resource pairing.

### P2ek · G2 / F2 / H4 · Conditions for planetary constants

1. Review the merged source, raw digest, seven statements and axiom dependencies. Only the verifier consumes the proof source.
2. Reject missing or mismatched pins, changed source, altered axioms and reordered declarations. Check MCP, Skill, offline assembly and the bilingual plan.
3. Keep production parsing and numerical policy unchanged. Verify the published package, rejection of older inputs and project replay before moving the geometry dependency.

### P2el · F2 / G2 / H4 · Exact rounding on the finite grid

1. Verify the MathLib4 0.1.12 source pin, compiled decoder dependency, eight declarations and ten synthetic controls. Reject changed bytes, reports and assembly pins.
2. Use an independent Rust consumer to extract 62 positive GM and 231 axis components from the reviewed gm_de440.tpc and pck00011.tpc files. Check the rational and bit pattern of each result using Lean. Exclude the nonpositive BODY905_GM.
3. Keep the assembly and MCP pins aligned. A certificate establishes a supplied pair only. The 19 differing generic reader candidates require the checked interface before migration.

### P2em · F2 / G2 / H4 · Check decimal token and word pairs

1. Pin the six MathLib4 0.1.13 declarations and their binary64 imports. Test malformed syntax, wrong words and exact range boundaries.
2. Capture final GM and RADII tokens through the same standalone parser. Check both reviewed kernels independently in one local batch and compare positive components to the P2el baseline. Keep exact zero separate.
3. Align assembly, MCP and Skill metadata. Reject stale files, digests and axiom reports. Preserve the existing runtime and record the unresolved proof boundary.

### P2en · G2 / F2 / H4 · Share standalone PCK records

1. Verify the tagged GeoCalc 0.2.23 package against the registry checksum and review the intervening CK options. Keep the existing CK query policy.
2. Remove the host's standalone assignment observer. Feed the provider's ordered final records to the local checker and preserve the local incremental reader for other pools.
3. Compare the two pinned inputs against the P2em evidence, including the rejected GM controls. Recheck MCP discovery, the project boundary and the compatibility of the two clients.
4. Compare multiple central bodies in one pinned request. Reuse the same per-variable lookup for every row. Test strict missing fields, invalid winners, repeated IDs and a reordered source set.
5. Refresh the eight input digests affected by the new provider. Lean replayed 48 scoped claims. The report for 399 components was byte-identical to P2em. Across five read-only MCP batches covering 145 bodies, 391 components matched the source, token and bit records. Each of eight zero GM cases rejected the whole request.

### P2eo · G2 / F2 / H4 · Classical osculating elements

1. Use the separate proof and geometry libraries for seven real claims and state conversion. Bind the verified GM and mission state once per request. Check Earth ownership and three inertial bases.
2. Reproduce the missing command. Exercise analytical quadrature, closed and open conics, degenerate input, duplicate times, source changes, saved project replay and the restricted tool list.
3. Invert the pinned ISS OEM cubic Hermite states and reconstruct each at its own epoch with the separate forward implementation. For 64 samples at intervals of 22.5 minutes, the largest component differences here were about 4.63e−10 km and 4.78e−13 km/s. This measures numerical round-trip consistency only.

### P2ep · G2 / F2 / H4 · Simultaneous relative motion

1. Resolve both endpoints at one epoch on one snapshot. Reuse the bounded grid for object.elements. Preserve both identities. Use GeoCalc for equatorial angles and the common access projection for range rate.
2. With Z = −8 km and VZ = +2 km/s, GeoCalc 0.2.23 state columns returned +2 instead of −2 km/s. Keep the host independent of the affected field. Check both Z directions, transverse singularities, time collisions, reversed endpoints and absent interpolated states. Pin the seven MathLib4 0.1.15 declarations separately.
3. Reopen the pinned ISS OEM project with the IERS daily table. Compare YARL, GODL and GRZL against the cubic Hermite state at 64 epochs each, spaced 22.5 TAI minutes apart. In this replay the largest absolute differences against direct Cartesian projections were 1.78e−15 km/s for range rate, 6.94e−18 rad/s for right ascension rate and 2.61e−18 rad/s for declination rate (rounded up). No independent orbit or STK accuracy conclusion.

### P2eq · G2 / F2 / H4 · Relative coordinates in the primary orbit

1. Follow the RIC and NTC conventions of STK Relative Motion. Reuse one snapshot, geocentric nadir axes, TAI grid and relative command. Require an Earth satellite as the primary.
2. Distinguish coordinates, projected differences of inertial velocities and sampled coordinate rates. Difference actual TAI nanosecond offsets. Return no sampled rates for one epoch. Check nonuniform quadratic differentiation and endpoint secants.
3. Register sources, Lean evidence, failure cases and tests for both formulas. Check rotating planes, retrograde and degenerate orbits and independent vectors. Recheck MCP, Skills, paired builds and authorization. STK numerical parity remains unverified.
4. Reopen the pinned ISS OEM project with daily IERS data. Use the cubic Hermite satellite as primary against YARL, GODL and GRZL. At 64 epochs per site from 0 to 1,890 TAI seconds at 30 s spacing, compare direct angular momentum axes and inertial velocity differences. Maximum absolute component differences rounded up were 3.64e−12 km and 3.56e−15 km/s. The in-track time difference differed by at most 3.42e−13 s and sampled frame rates by 9.15e−14 km/s. These are internal comparisons.

### P2er · F4 / F5 / H4 · Constellation membership and access

1. Persist ordered physical member IDs, reject invalid references and test rename, cascade removal, undo and reopen.
2. Compare a directed group query with the same explicit timeline tracks, including simultaneous windows, filters and transitions. Reject invalid bounds and empty queries.
3. Check the desktop inspector, browser member filter, generated Skills, local MCP and hosted denial. Keep multi-hop chains and independent STK verification open.

### P2es · F15 / H4 · Directed chains

1. Persist endpoint IDs, directed links and filters. Reject unused links, cycles, repeated pairs and references to groups. Check removal and undo.
2. Solve each leg once. Intersect the windows on each complete path, then take their union. Check that a simultaneous pair on different relays cannot produce a path.
3. Check the object tree, saved timeline isolation, local MCP, generated Skill and hosted denial. Verify reported tick arithmetic separately from event detection and STK comparison.

### P2et · F15 / H4 · Remaining-duration routing

1. Reuse solved windows and the shared TAI sweep. Keep the original command response when no policy is supplied.
2. Check stable ties, loss, gaps and instantaneous handovers against exhaustive small schedules and the integer Lean lemma.
3. Compare the editor with local read-only MCP, validate candidate order and reject stale reports. Keep hosted access closed.

### P2eu · F15 / H4 · Strand sampling

1. Preserve the existing duration response. Build a bounded TAI grid with an optional union of solved strand edges.
2. Test discrete choices and hold times across all three-path, four-tick masks. Check the Lean cell lemma and compare edge replay with the boundary schedule.
3. Display sampled and exact lanes together. Check light and dark contrast, read-only MCP, localized captures and rejection by hosted project sessions.

### P2ev · F15 / H4 · Chain graphics

1. Reproduce the mismatch between a focused link and a selected route. Bind frames to checked complete strands on the TAI timeline.
2. Reuse one link set for 3D, the ground map and PNG export. Check handovers, expiration, hidden endpoints, row order, shared links and stale revisions.
3. Audit the interval lemma, compare the Rust consumer with local MCP, inspect both themes and verify that hosted tools retain their existing permissions.

### P2ew · F15 / H4 / I2 · Project Chain playback

1. Reproduce unavailable Chain playback without a duplicate timeline. Review read-only project scope, revision binding, recovery and output limits.
2. Share reconstruction of Chain, continuous and sampled results in the report library. Bind browser playback to the authorized object catalog, check source identities and reuse the desktop TAI frame API.
3. Exercise handovers, expiry, visibility, reordering, same-name views, corrupt results and denied requests. Compare Rust, web and authorized project paths. Check both histories, paired assets and rollback.

### P2ex · N7 · Reproducible orbit comparison

1. Freeze the satellite, source, Earth axes, time scale, grid, reference version and limits before reading an OEM.
2. Compare original CCSDS nodes with mission states. Require exact epochs, reuse the binary64 decoder and audit the scaled norm criterion with Lean.
3. Check published vectors, corrupted inputs and replay. External evidence stays outside git.

### P2ey · Satellite lighting intervals

1. Review the three lighting groups, boundaries and duration in the STK report. Reproduce rejection of this report kind.
2. Reuse simultaneous geocentric states, solar ephemerides and the dual cone geometry. Check each identity and refine observed changes in TAI nanoseconds, keeping both penumbras.
3. Use independent geometry, published orbit inputs, pinned kernels and negative cases across Rust, commands, MCP, authorized projects and exports. Check the classification conditions in Lean.

### P2ez · Lighting playback

1. Validate project identity, provenance and the three phase groups in the Rust report layer. Keep the solver on the existing back end.
2. Show sunlight, penumbra and umbra on separate lanes in the floating timeline on both clients. Use the existing playhead and preserve access tracks and statistics.
3. Test stale revisions, mismatched and missing ephemerides, boundaries, zoom and 3D synchronization. Inspect both rendered clients.

### P2fa · F5 / F7 · Lighting access constraints

1. Check six lighting conditions and reproduce rejection. Review visibility, solar sources, epochs and frames at both endpoints.
2. Use one solar position for each access probe. Resolve intermediate penumbra between full sunlight and umbra. Preserve rejection indices and timing evidence.
3. Check independent geometry, lighting reports, damaged evidence, incorrect sources and authorized projects. Verify command, Rust, MCP and report consistency, Lean and both builds.

### P2fb · F5 / F7 · Directed angle constraints

1. Check the STK angle and Sun references and reproduce missing constraints. Separate the local horizon from geocentric nadir.
2. Share one solar source, use registered direction and nadir formulas and follow angular limits across north. Preserve the ordered rejection evidence.
3. Test with independent geometry, narrow windows, saved views, reports and authorized replay. Check Lean inequalities, native and WASM builds.

### P2fc · F5 / F7 · Endpoint intervals and access duration

1. Review STK Temporal Constraints. Reproduce availability and downtime shorter than a sample step. Define inclusion, exclusion, overlap, touching intervals and epoch boundaries.
2. Union each list on the scenario TAI nanosecond clock and intersect availability at both ends. Insert exact cuts into the probe grid. Filter each resulting window by its estimated duration. Preserve cause indices, time evidence and the search budget.
3. Check against an independent discrete set, real passes, reports and saved replay. Verify integer relations in Lean, MCP, native, WASM and authorized projects. Do not infer light time or numerical parity.

### P2fd · FF12 / F5 · Interval files and mission clocks

1. Check the STK 13.1 public format using synthetic leap seconds, different epochs and short outages. Separate file limits from solver limits.
2. Centralize exchange in formats and use the shared clock and access filters. Bound the text and count optional fields. Reject the document if converting through mission minutes changes a TAI tick.
3. Audit integer rebasing in Lean. Check instants in Rust, MCP, the desktop editor and web exports. Keep live STK interoperability open.
