# STKCraft integration standard and work plan for six modules

One work list covers time, geometry, environment, formal evidence, space safety and private project authorization. See [the authoritative plan](../module-assembly.md).

Updated 2027-01-01 · P2fd

This mirrors the cross-repository responsibility and acceptance list under the [project plan](project-plan.md). Each project references work IDs and maintains its implementation, API examples and vectors. Each row counts one independently reviewable deliverable. No hours or completion percentages have been estimated.

## One entry point

Desktop and WASM share object, timeline, camera and command semantics. A host checks project scope before calling the compute API or engine. The engine coordinates scenarios, resources and results. `stkcraft-modules` isolates external library versions. CLI, MCP and Skill consume the same `knowledge.status.modules`. Discovery does not launch programs, transmit projects, grant access or certify results.

| Owner | Responsibility | Current route and limits |
|---|---|---|
| [STKCraft-time](https://github.com/spacelibres/STKCraft-time/tree/6bf24b632d9e8889a73df5fca00e5ee97fa6dd06) | Civil time, leap seconds, scales and EOP time components | MIT 0.2.10. Gregorian day numbers, UTC ↔ TAI, leap data, offset lookup, leap-aware UT1 interpolation, implicit ET, inverse and rate are linked. The host retains its persisted origin and policy version |
| [STKCraft-Geocalc](https://github.com/spacelibres/STKCraft-Geocalc/tree/75281c37ccbb4ba7d0768c25f8be2b7d664b4539) | Vector coordinates, body geometry and kernel evaluation | MIT 0.2.23. Spherical directions, WGS84, rotation matrix to quaternion conversion, selected SPK records CK snapshots and standalone text PCK records. Time-only consumers omit geometry |
| [STKCraft-SpaceEnv](https://github.com/spacelibres/STKCraft-SpaceEnv/tree/3598e1e0c0ab8f4e7b79a3b7e34ae9b3c6c11902) | Atmosphere, magnetic fields, radiation models and coefficients | 0.1.65 includes LGPL and pins time 0.1.30. Atmosphere, internal field and historical spectra tested through a standalone MCP service. No direct linkage or exchange of internal epoch values across versions |
| [STKCraft-MathLib4](https://github.com/spacelibres/STKCraft-MathLib4/tree/98e4d3a6730adff2608dee5c23701f6da65f6e12) | Formula IDs, theorems, assumptions and evidence releases | 0.1.16 pinned to the merged commit for verification only. Use `knowledge.search` for scoped evidence |
| [spacesafety](https://github.com/spacelibres/spacesafety/tree/b14487f4d30f15d6d4ac223ffbe1abc20d1ca9b5) | Screening, covariance and collision risk | 0.1.237 is a repository reference only. Independent service. No source or linked dependency. Local Rust handoff requires per-pair authorization. No live transport |
| Private identity and project service | Registration, authentication, recovery, grants, ownership and revision conflicts | Public clients consume authorized project operations. Keep passwords, personal data, private addresses and keys out of the public repository |

## Interoperability contract

- Persist continuous TAI as integral seconds and nonnegative nanoseconds in `EpochParts`, relative to 2000-01-01 UTC midnight. The library origin is TAI midnight that day. Only `Epoch::to_module/from_module` shifts the seconds field by 32. Never apply the observation date's offset as an origin shift. Name the UTC, UT1, TT, TDB and ET models. Preserve the [versioned UTC policy](leap-seconds.md).
- Use the selected, validated LSK with `ImplicitEtModel`. ET and dET/dTAI come from the same fixed point. Multiply velocities measured per ET second by this ratio once. Query the matching time MCP via `modules.time.implicitEt.evidence`. The argument is a model ID. The catalog does not route user data or trigger a service.
- Apply [NAIF assignment semantics](https://naif.jpl.nasa.gov/pub/naif/toolkit_docs/C/req/kernel.html) for replacement and accumulation in external LSKs. Check `modules.time.lsk` for the supported UTC midnight and offset convention. Preserve source order and reject nonexistent dates. A manual load permits inspection. Both managed installation and mission evaluation require a full policy match. Recheck the SHA-256 after reformatting a source.
- A state carries target, center, frame, exact instant, coordinates and units. Default inertial states use ICRF, km and km/s. Name TAI or TDB for velocity derivatives. Angles use radians. Distinguish radial direction, ellipsoid normal and display axes. Camera focus cannot identify the physical origin.
- The host ephemeris catalog owns typed body identity. `BodyId::catalog_id` is the external project code. The 32 typed records project into the full catalog. Numeric NAIF IDs join sources. Display text cannot determine a physical host. The WGS84 axes come from `stkcraft-math` and AU in km from `stkcraft-ephem`. Never substitute a catalog radius for a reference ellipsoid or a local terrain sample.
- Mount inputs read-only and check source, version, SHA-256, coverage and prediction flags. Different LSK bytes retain distinct hashes even when the transitions agree. Use [CCSDS exchange rules](scientific-data-exchange.md). Distinguish missing data, coverage, provenance mismatch, denied access and calculation errors. Never fill a missing result with zero.
- Server-side authorization must check session, project, capability and revision on each protected operation and reject expired and cross-project requests. Static discovery, UI switches and transport authentication cannot establish project grants. Coverage across all entry points is pending.
- Freeze old contracts and negative cases first. The sole owner supplies Rust APIs, sources, units, domains, tests and proof status. Compare independently, redirect callers, remove old paths and pin versions. Roll back to a verified dependency set. Parallel evaluation belongs in verification only. Never change physical models silently.

## S1 disclosure boundary

The trusted project host calls `Engine::handoff_spacesafety` with the expected scene revision, scenario-relative minutes and two `CovarianceInput` records. Bind each record to `Scenario::state_identity` at the same instant. Use explicit source presence for all 21 lower entries. An OPM that already filled missing fields with zeros cannot supply that evidence.

| Local review only | Allowed outward data |
|---|---|
| Authenticated project and consent, scene revision, recipient, ordered object IDs, exact pair | One `EpochParts` in mission TAI and two geocentric ICRF position and velocity vectors with their respective covariances |
| Session, credentials, identifiers, names, files, TLE, provenance and paths stay local | Rows X, Y, Z, VX, VY, VZ use km and km per TAI second. Each covariance entry uses the product of its row and column units, in CCSDS ODM 502.0-B-3 lower triangle order |

The private host implements `SpaceSafetyHost` and checks current consent for the whole pair. Deny partial or revoked scope. Each delivery consumes one permit. Failures cannot trigger a retry. This is a typed in-process boundary. No remote endpoint, automatic export, command or MCP submission is enabled. S2 must validate the actual recipient, service contract and numerical results separately.

### P2cm · Local covariance validation

The format library checks CCSDS field presence, order, range and symmetry in `checked_covariance_entries`. The engine passes the 21 entries to `stats.covariance.psd` in the math library. Indefinite inputs fail before authorization review. The check uses the supplied binary floating-point values and accepts singular positive semidefinite matrices. Never fill missing data, clip negatives or change the diagonal. Passing this check cannot establish statistical calibration.

The engine and clients that support `knowledge.status` can read the same ID from `modules.safety.covarianceCheck.formula` in the result. See [formal methods](formal-methods.md) for the scope. The independent service owns encounter and risk models. S2 service verification still depends on I1.

## P2di · H4 perturbations in Earth orbit

- DE440s `hpop.de440s.tt.dualCone.v2` · SPK SHA-256 `c1c7feeab882263fc493a9d5a5b2ddd71b54826cdf65d8d17a76126b260a49f2` · LSK SHA-256 `678e32bdb5a744117a467cd9601cd6b373f0e9bc9bbde1371d5eee39600a039b` · GM SHA-256 `924ddf4fb9ead9fe8a1aa55780bcabde40b09d00065d58226e24b68d8092f140`
- The time library converts TAI to ET. GeoCalc evaluates SPK records and angular separation. The ephemeris library supplies geocentric geometric positions. The orbit library rotates them into TEME at each stage for differential gravity and solar pressure with a spherical Earth dual cone. SpaceEnv supplies density only.
- Match `modelPins.lunisolar`, the MCP catalog and state sources. The host checks DE440s and the active LSK before computation. GM constants are checked against their source file in the external test. Reject missing, mismatched or out-of-range data without downloads or analytic fallback.
- Change the model ID when conventions or parameters change. Recompute states, reports and replays. Standalone Rust retains analytic preview. See [P2di](superpowers/plans/2026-12-21-mission-foundations.md) for sources, units, measurements and proof limits.

## P2dh · H4 truncated gravity

- EGM96 `egm96.tideFree.itrf.cartesian.v1` · GFC SHA-256 `5247a9e9c316dd2c8f8fd491d53be0e163cb5cb3676b021754240cc9e44cb43b` · 8×8 SHA-256 `6fd4f2fccbf7b67ac8db4c687a1b59e9aab4d65722b27ed326fadf40bb3d5b2c`
- `stkcraft-modules` owns constants, version and coefficients. The assembly export reuses the MCP model record as `modelPins.egm96`. Reject export if either plan conflicts with the record. Revise the identifier and recompute trajectories when coefficients or evaluation conventions change.
- `stkcraft-astro` evaluates the static 4×4 and 8×8 fields. Every integration stage uses `stkcraft-frames` to rotate into fixed axes and rotate the force back to TEME. Projects use the selected Earth orientation. Standalone `propagate` assumes zero EOP. Use `propagate_hpop_with_orientation` for supplied data.
- Only the exterior field at or above the reference radius is supported. Missing bound orientation or domain failures return errors. See [P2dh checks](superpowers/plans/2026-12-21-mission-foundations.md).

## P2dg / P2dj / P2dk · Version control and scientific review

- Match `schema`, `workspaceVersion`, `planRevision` and `updated` against `knowledge.status.assembly`. A PR can contain several plan revisions. For each revision, record changes, migration, validation and limitations under the same product version in both logs. Date the change bullet. Unrelated product updates can keep an existing revision.
- `planChangelog.version` identifies the version containing that review. Use the repository-relative paths in `zh` and `en`. Each SHA-256 covers the full UTF-8 file with CRLF converted to LF. Digests alone cannot establish correctness or identify every build of the same plan. Save the actual Git commit and input digests for reproducibility.

- Match public versions, revisions and package digests to `stkcraft-modules`. Export rejects simultaneous drift in both plans. The `providerPins.*.changelog` link identifies the reviewed commit. See [P2dj](superpowers/plans/2026-12-21-mission-foundations.md) for upgrade and rollback checks.

- `cargo xtask assembly` exports `providerPins`. Time and geometry use registry versions and package digests. Environment lists the service interface version. Formal evidence has a commit and a separate digest. Safety `referenceVersion` and `revision` describe the reviewed repository only. Service `version` remains null. Keep private versions and history in the private repository. Halt adoption on conflicting pins, drift or missing evidence. Preserve the last verified inputs.
- Record the version, reason, affected models, compatibility, rollback and observed results in the owning repository. Update host pins, both changelogs and the acceptance item by PR. Retain the original inputs, tool versions and reference values. Replay the same project before and after an upgrade, separating numerical effects from interface changes. For rollback restore the lockfiles, component revisions and original data together, then verify before regenerating results.
- Require provenance, version, units, frame, time scale and validity for applicable parameters. Leave undocumented quantities missing or unverified. Keep synthetic test values out of confirmed models. Record same-scenario black-box differences for each STK comparison. Check formulas, scoped proofs, Rust, MCP and Skill separately. Exclude unmeasured cases from parity claims.
- F2 has one owner for the eight proof inputs. Only `xtask` uses the pinned Git package. Run `cargo fetch --locked` to populate the cache for offline checks. Read-only MCP reports the version, revision and `bundleSha256` in `knowledge.status.modules.formal`. See the [verification record](superpowers/plans/2026-12-21-mission-foundations.md).

### P2fd · External interval lists

`formats::stk_int` owns [STK interval list exchange](access-time.md). Epochs and leap seconds go through the mission clock. The engine checks nanosecond round trips before sending normalized filters to access. The input document and optional fields stay with the caller.

### P2fc · Access intervals and duration

Shared modules resolve endpoint schedules on the TAI clock. Access probes schedule edges and playback checks membership, causes and duration. See [temporal constraints](access-time.md).

### P2fb · Directed angle constraints

Ground elevation to the Sun and azimuth limits share the access clock. The host resolves the axes and verified ephemeris. The modules layer defines angle bounds and the compute API verifies solve evidence. See [angle constraints](access-angles.md).

### P2fa · Lighting access constraints

The access solver evaluates surface and satellite lighting at the same instant. The engine verifies the solar source and `compute-api` checks the counts and models. Reports and MCP use the same access result. Ground sites use the local horizon and satellites use spherical occultation. See [usage and limits](lighting-times.md).

### P2ez · Satellite lighting playback

The desktop and WASM clients share the [lighting interval](lighting-times.md) checks and seek logic in `report`. The timeline renders validated results without solving for contacts again. Project permissions and access interval operations are unchanged.

### P2ey · Satellite lighting intervals

F5 / F7 shares Earth shadow geometry in astro, event refinement in access and formatting in report. The engine pins satellite and solar inputs. See [lighting reports](lighting-times.md) for scope and verification.

### P2ex · Orbit measurements

N7 uses the mission service, CCSDS readers and exact binary64 units. The [procedure](orbit-comparison.md) separates external comparisons from public regression tests. No project permissions change.

### P2ew · Chain playback on an authorized project

The web workspace now offers existing Chains separately from named timelines. Select a Chain, choose longest or shortest duration, optionally enable fixed sampling and strand edges, then compute. The three lanes switch between active strands, continuous selection and sampled selection (when requested). Clicking a clip seeks the common playhead. Only links with two visible, current ECEF anchors are drawn. Sampling is discrete and does not certify event accuracy.

This extends P2es–P2ev beyond local playback. The 13 read-only project queries now include `chain.access`, alongside five knowledge queries. Check `tools/list` for the selected revision and scope. Editing Chains stays local. Both clients validate the returned legs, duration policy and sample grid through `stkcraft_report::chain::checked_chain_playback`. The existing `stkcraft_engine::intervals::checked_chain_playback` entry point remains available.

### P2ev · Chain graphics at the current epoch

Open a solved Chain and click the header of its complete, continuous or sampled lane. Click the active header again to hide the links. The scene keeps following the playhead when the timeline is closed. Reordering tracks preserves the directed graph. An eye or solo control masks individual connections after path selection. Hidden objects, stale revisions, gaps and expired selections cannot supply active links. The inspector marks the selected links. The ground map splits schematic lines at the date line. These lines convey connectivity and have no ground distance or flight time meaning.

For local `chain.access`, pass `cursorOffsetNs` as a signed canonical decimal string with `durationOrder`. The origin is the scenario epoch, not the start of the analysis. At the stop cursor every list is empty. Compare `chain.frame.all`, `continuous` and, when requested, `sampled`. Strand numbers start at one. Each directed object ID pair appears once. Check the echoed offset and current revision before use. The public Rust API `stkcraft_engine::intervals::checked_chain_playback` validates the projection and returns a reusable `ChainPlayback`. Call `frame_at_ns` with zero-based Rust strand indices in the result. No new hosted permissions.

[STK animation graphics](https://help.agi.com/stk/content/chains/chain-02.htm) and [strand sampling](https://help.agi.com/stk/Content/chains/chain_optimalpath.htm) inform this design. The interval and seam lemmas cover ordered spans and real-valued interpolation. Pixel rounding, physical access accuracy, STK comparison and end-to-end refinement remain unverified.

### P2eu · Sampled chain display

The Rust report library adds `analyze_duration` with an optional `StrandGrid`. Its result retains the continuous service and adds an optional `sampling` field. Rust consumers constructing or destructuring `DurationRoute` must account for this new field. For local `chain.access`, try `{"name":"Relay","durationOrder":"shortest","sampleStepNs":"300000000000","includeStrandEdges":true}`. The positive step is a canonical decimal u64 in nanoseconds. With no step, the response remains unchanged. The desktop accepts whole seconds from 1 to 86400. Both cap the combined set at 20000 distinct instants.

As in [STK Strand Analysis](https://help.agi.com/stk/Content/chains/chain_optimalpath.htm), hold the last sample for display. STKCraft uses the analysis start as the animation origin. The exclusive stop closes the last cell without a new decision. With edge inclusion, merge the regular grid and every complete path start and stop inside the range. Reevaluate on expiry of the chosen window, including reacquisition on the same path. In `chain.sampling.samples`, one-based `segmentNumber` selects a display segment or is null during a gap. An instantaneous ranking can differ from the held choice. The sampled digest binds the routing digest.

`validNs` counts display within the selected window. `missedNs` counts service lacking a valid display. `expiredNs` counts display beyond the selected window. The last two may overlap. Keep `chain.complete` for physical availability under the supplied model. Lean checks that a half-open window has constant membership inside a cell with no interior edge. The proof assumes supplied endpoints. It does not certify event detection, grid construction or Rust correspondence.

### P2et · Selecting a route by remaining time

For local `chain.access`, omit `durationOrder` for coverage only or pass `{"name":"Relay","durationOrder":"longest"}`. The desktop timeline starts with `longest` and also offers `shortest`. Both use `stkcraft_report::intervals::route_by_duration`. At acquisition or loss, rank all available paths by the remaining part of their current window. Ties prefer the smaller strand number. Hold the winner until loss, even when another route becomes available. [STK Strand Analysis](https://help.agi.com/stk/Content/chains/chain_optimalpath.htm) describes sampling. Here the decisions use the supplied half-open TAI windows at their solved boundaries.

Read `chain.routing.segments` in order. `rankedStrands`, `strandNumber` and `windowNumber` use one-based indices into the paths and their respective windows. Only continuous changes count as handovers. Check decimal nanoseconds and the routing digest against the same chain context. Lean checks remaining-time order and a minimum step count for longest-first coverage of each connected interval under instantaneous switching. This assumes valid windows and legal decisions. It excludes link physics, window detection accuracy, Rust refinement and comparison with STK. Hosted permissions are unchanged.

### P2es · Directed chains

The scenario owns connection IDs and constraints. The engine projects one timeline, resolves paths and uses the report interval sweep. Read `chain.complete` for end-to-end access. The underlying timeline's `any` and `all` compare individual connections. A one-based connection number indexes `view.tracks`, never the sorted source list. The three chain commands are local only.

### P2er · Constellations and simultaneous access

F4 stores ordered physical object IDs in `scenario`. F5 expands member pairs through the timeline solver and reuses `access.interval.accumulate`. This adds no physical model or Lean claim. H4 exposes [constellation.access](mcp.md#constellationaccess) locally. The browser filters existing project rows without expanding the hosted tool list.

### P2eq · Orbital axes and sampled rates

G2 reuses the geocentric nadir axes and both mission states. The frames crate owns rotations and mathlib owns differences. F2 verifies two new declarations in the pinned bundle. H4 exposes `orbitalFrames` through [object.relative](mcp.md#objectrelative) without expanding project permissions.

### P2ep · Relative state

H4 resolves both endpoints from one snapshot on a common TAI grid. G2 supplies the inertial vector and equatorial coordinates from GeoCalc. The shared access.range.rate projection handles the signed range rate including the negative Z axis. F2 pins seven real identities. [object.relative](mcp.md#objectrelative) is local only. No project format change.


### P2eo · Classical osculating elements

G2 reuses GeoCalc 0.2.23 state conversion. H4 supplies one mission snapshot, Earth ownership, inertial axes, TAI epochs and a verified GM binding. F2 checks seven real conic claims from MathLib4 0.1.14. The local read-only [object.elements](mcp.md#objectelements) query serves single epochs and time series.

### P2en · One standalone reader for runtime and evidence

G2 uses GeoCalc 0.2.23 for a file's final decimal tokens and binary64 values. The host owns file digests, priority and physical selection. F2 consumes the ordered records directly. H4 publishes the profile in `modules.geometry.textPck`. The native pool keeps its own conversion and the existing CK policy is unchanged. See [the local checks](formal-methods.md). Use the same kernel set to compare up to 32 bodies in one read-only operation.

### P2em · Standalone decimal checks

F2 checks six declarations against `providerPins.formal.decimal64Sha256`. G2 reuses the host's final standalone GM and RADII assignments. H4 exposes `modules.formal.decimal64` for discovery. Run the [local audit](formal-methods.md) separately from the service and never submit paths through MCP.

### P2el · Rounding on the finite binary64 grid

F2 compiles the packed decoder from the pinned formula bundle before checking the eight binary64 declarations. Compare `providerPins.formal.binary64Sha256` with `modules.formal.binary64.sourceSha256` in MCP. G2 keeps the existing parser. H4 distinguishes exact rational certificates from decimal parsing and kernel accuracy. See [formal scope](formal-methods.md).

### P2ek · Mathematical conditions for planetary constants

G2 retains the current reader and source priority. F2 checks [PckConstants.lean](https://github.com/spacelibres/STKCraft-MathLib4/blob/b67fa7d71c3d9affbc12aee6155659f6317b1977/formal/GeoCalc/PckConstants.lean), seven declarations and their respective axiom sets. Match `providerPins.formal.pckConstantsSha256` in the offline plan to `modules.formal.pckConstants.sourceSha256` from `knowledge.status`. H4 checks [the assumptions](formal-methods.md). The isolated GeoCalc 0.2.22 experiment leaves the production dependency unchanged.

### P2ej · Tool scope for a selected project

The host calls `stkcraft_mcp::serve_project` and checks the grant and selected revision on every transfer. The MCP session intersects its read-only catalog with `PROJECT_QUERIES` and five static knowledge operations. The same list controls discovery, calls and task admission across renegotiation. A command described by the public catalog can still be unavailable in a project. See [MCP](mcp.md).

### P2ei · One reader for planetary constants

The host classifies text kernels by a standalone identifier on the first nonblank line. Comments cannot change the type. See [NAIF text kernel assignments](https://naif.jpl.nasa.gov/pub/naif/toolkit_docs/C/req/kernel.html) and [planetary constants](https://naif.jpl.nasa.gov/pub/naif/toolkit_docs/C/req/pck.html).

- `TextPck` owns numeric and nonnumeric definitions. The selected files must have active assignments. The standalone reader rejects incremental assignments because one file digest cannot describe a combined pool. Local inspection still permits file-local appends.
- `Engine::body_constants` and project GM verification share the checked reader. A GM requires one positive finite value in km³/s². The three positive finite semi-axes are in km, in file order. Only an absent exact variable name permits using an earlier source. Each winner retains its own digest. This host contract neither selects a dynamical convention nor attaches a gravity model.
- Decimal values use nearest binary64 with ties to even. GeoCalc 0.2.18 uses a different conversion in its pool reader. On the two files pinned by `text_pck_reads_verified_gm_and_axes_in_one_mcp_session`, IDs 0 through 1000 yielded 62 positive GM values and 231 radii components. All components matched. The 19 differing GM values were separated by 1, 2 or 5 binary64 steps (16, 2 and 1 cases). This observation sets no tolerance. ID 905 had a zero GM and failed validation. Preserve the reader and source order for replay.
- Inspect `modules.geometry.textPck` before calling local `kernel.constants`. Order is bound by the set digest. Project tools cannot load or query local files. See [the proof scope](formal-methods.md) and [CLI invocation](cli.md).

### P2eh · Isolate the two query history controls

G2 compares each outcome with the first call on a fresh reader and, separately, with a reader that retains native history. For 60,198 input rows in the GeoCalc regression corpus the controls differed in 275 cases. The opt-in source candidate matched the first-call control in both orders and retained the ordered baseline in default mode. This cross-version comparison shares code. It establishes neither physical accuracy nor independent native validation.

F2 pins [MathLib4 0.1.10](https://github.com/spacelibres/STKCraft-MathLib4/blob/431791aaff4b02b54c952f4a94af7b75faf0172a/formal/GeoCalc/CkHistory.lean) and checks the exact axiom set of each theorem. H4 still uses released GeoCalc 0.2.18. The reset precondition does not hold for the native sequence. Keep the P2eg result check. Switching the host requires a separately reviewed package digest and an explicit history policy in the source identity.

### P2eg · Checking results across reader histories

The P2ef check repeated requests in the same reader history. A separate Rust application reversed both time domains using new readers. Of 54,768 queries, 384 CK6 rates differed. No difference was found in sample selection, time or matrix in this fixture. GeoCalc preserves native CK6 history after a gap transition. Keep the original references and pin the evaluated result as well as the source.

H4 compares `expectedResultSha256` before returning a replay. G2 retains ownership of selection. The result pin is a consistency check, with no claim of correctness or independence from query order. See the [CLI contract](cli.md). A client requiring this check must refuse an older catalog without `replay.resultPin`.

### P2ef · Replaying CK without changing the request

T2 owns both continuous clock conversions. G2 still selects the CK record. F2 reuses the common-unit theorem in MathLib4 0.1.9 for exact tick distances. H4 supplies a source-bound argument set for the existing command. Rust, CLI and MCP share the [same contract](cli.md). No extra reader or project format.

All 27,384 nonnegative requests in the pinned CK4–6 fixture replayed identically in the tick domain. The corresponding ET requests with measured test limits also replayed identically in their own domain. Changing domains altered 10,168 counts and 168 hit states. These counts apply only to the test fixtures. On rollback to 0.1.127 remove use of the new fields and do not rely on the old flag for exact acceptance.

### P2ee · CK queries from ET

T2 converts TDB seconds past J2000 to continuous ticks and back with the bound SCLK. G2 retains segment priority and attitude evaluation. H4 calls `CkSnapshot::pointing_at_et` through the existing local command. Clients choose exactly one time input. Tick tolerance and the absolute ET limit are independent and default to zero. Host approval and file scope are unchanged.

F2 checks five more statements in MathLib4 0.1.9. Verify the twelve CK window names in order and check the digest. See the [command contract](cli.md) and [proof limits](formal-methods.md). Restore the 0.1.126 host and the matching 0.1.7 evidence together when rolling back. No change to v2 pins or saved projects.

### P2ed · CK tick tolerance and output axes

The native source is unchanged by a request for another inertial output frame. The host passes the request to GeoCalc 0.2.18, without changing the clock or applying a second rotation. Only a single native inertial frame can be converted to another built-in inertial frame. A segment in unexpected native axes is an error. A query cannot supply files or change the binding.

Use a fresh v2 source digest. A rates-only search in overlapping segments could affect a subsequent attitude-only result through shared provider state. When an instrument has both kinds of records, two independent checked readers consume the same verified image. The input cap stays at 32 MiB per CK. Budget for a second image during loading and for both readers on mixed instruments. No source is reread.

Read [the CLI contract](cli.md) and [clock window evidence](formal-methods.md). The output ET and orientation belong to the same returned tick. Matching a window is a search rule. It does not establish a physical pointing or timing uncertainty.

### P2ec · G2 / T2 / H4 Native instrument pointing

The host moves one verified `Type1Clock` into `CkSnapshot` and calls `Engine::bind_pointing` once. The same `kernel.pointing` handler serves Rust, CLI and local MCP. GeoCalc 0.2.18 evaluates the native orientation. The time provider interprets continuous encoded ticks. Both remain pinned. The host neither infers a spacecraft ID from an instrument nor applies a frame conversion. See [CLI](cli.md).

`kernel.list` reports `pointingSource` only for this binding. Its SHA-256 covers a domain tag, CK, SCLK and optional LSK digests, spacecraft, instrument, native frame, geometry and time package identities. Each field is length-prefixed. The ordered orbit kernel digest is unchanged. One source cannot replace another in a live host. Descriptor count is not an availability test. The authenticated project allowlist has no pointing or file-loading command.

Only the legacy five-integer type-3 fixture uses [short-arc quaternion interpolation, Khronos glTF 2.0 appendix C.4](https://registry.khronos.org/glTF/specs/2.0/glTF-2.0.html#spherical-linear-interpolation). For a zero angle use the limiting weights. At a half-turn retain the arc selected by the stored signs. Exact nodes retain their normalized signs. Validate the entire time order before returning an attitude. Missing rates stay absent. This fixture has no algorithm proof or native CK certification.

### P2eb · G2 / F2 Quaternion evidence and the active evaluator

Read `knowledge.status.modules.formal.quaternionScale` alongside `modules.time.spacecraftClock.ck.snapshot`. MathLib4 0.1.6 supplies seven real identities with a distinct SHA-256 and axiom audit. GeoCalc 0.2.18 remains pinned to the registry. A zero, subnormal or nonfinite squared norm triggers an error in checked evaluation. There is no implicit rescaling, interpolation guarantee or upgrade of a formula verdict.

### P2ea · G2 / F2 / H4 CK snapshots and direction geometry

- [Native CK segments](https://naif.jpl.nasa.gov/pub/naif/toolkit_docs/C/req/ck.html) use continuous encoded spacecraft ticks. Provide the original bytes, an independently trusted SHA-256 and the explicit spacecraft, instrument and frame binding to `Type1Clock::ck_snapshot`. Keep the SCLK and LSK identities separate. The immutable snapshot accepts explicit little- or big-endian IEEE files up to 32 MiB. The file API rechecks blocks on the same handle and uses the same decoder within that limit. Larger files support little-endian descriptor reads only.
- Query `CkSnapshot::pointing` at zero tolerance in ticks. The matrix maps reference components to instrument components. Following [CKGPAV](https://naif.jpl.nasa.gov/pub/naif/toolkit_docs/C/cspice/ckgpav_c.html), angular velocity describes the instrument relative to the reference frame, in rad/s in reference axes. Requesting rates excludes segments without rates. A coverage miss is empty. File failures and a selected segment in another frame are errors. Endpoints cannot establish continuous pointing. The local Rust API owns data access. MCP describes the interface.
- `knowledge.status.modules.formal.ckLayout` lists the seven separate integer theorems. The assembly field `providerPins.formal.ckLayoutSha256` binds this input. Whole-algorithm certification and GeoCalc SCI-025 extreme quaternion cases remain unresolved.
- Cone tests use GeoCalc normalization and an inclusive transverse/axial predicate. Solar incidence and occultation require simultaneous, finite, nonzero directions in a common frame. [VSEP](https://naif.jpl.nasa.gov/pub/naif/toolkit_docs/C/cspice/vsep_c.html) defines the separation angle. The host additionally rejects a zero direction. Check `coneModel`, lunisolar model v2 and the package digest. Recompute affected events and reports while keeping original projects intact.

### P2dz · T2 / H4 TLE epochs

1. The host time adapter owns [CelesTrak fields 1.7 and 1.8](https://celestrak.org/columns/v04n03/). Decode columns 19–32 once, before checking a strict checksum against the original bytes. Keep left space padding on integer fields. Reject signs, exponents, invalid ordinals and incomplete fractions in both import modes. Years span 1957–2056 before normalizing day 000 to the previous December 31.
2. `stkcraft_time::epoch_from_tle` uses the existing mission UTC midnight and leap policy from 1972. Each of the 100,000,000 ticks in a nominal day spans 864,000 ns. The field cannot encode a leap second. Recover a tick only when the normalized day round-trips exactly. Preserve general ordinal conversion for finer edits. Relative propagation can use earlier labels without inventing a UTC offset.
3. MCP and Skill expose `modules.time.tleEpoch`. `Stkcraft.module_tle_epoch` covers the year window and integer tick arithmetic. Parsing, calendar validation, floating point, Rust correspondence and SGP4 remain outside the theorem. The independent replay procedure is in [the implementation plan](superpowers/plans/2026-12-21-mission-foundations.md).

### P2dy · T2 / H4 Bulletin A support and forecast use

- [USNO](https://maia.usno.navy.mil/ser7/readme.finals2000A) specifies separate quality flags for polar motion and UT1. STKCraft-time 0.2.10 decodes UT1 and its flag from Bulletin A. The time adapter checks dates in source order before the provider can sort, deduplicate or skip values. Only a blank dated tail is allowed after populated rows. Frames reads the polar fields on the same rows. No Bulletin B substitution, extrapolation or gap filling.
- For UT1 use `DailyUt1::from_finals2000a` and `window(epoch, allow_predicted)`. An exact midnight uses that row alone, even the last one. An interior time requires both rows and uses elapsed TAI nanoseconds on that UTC day. For a frame transformation use `Finals2000A::sample`, which also checks polar motion. Keep predictions disabled unless authorized. `Eop::parse_iers` is a legacy inspection view without the quality flags.
- The MCP catalog `modules.time.bulletinA` and the Skill identify the same policy. `Stkcraft.module_eop_support` covers flags with nonzero weight and explicit consent. `Stkcraft.module_dut1` concerns the real offset identity. Neither proves source accuracy or the Rust decoder. Reproduce the pinned file checks with `cargo test --locked -p stkcraft-frames --test finals -- --include-ignored` and the reviewed `STKCRAFT_IERS_A` file.

### P2dx · T2 / H4 Gregorian days and UTC labels

- Chrono checks the date. STKCraft-time 0.2.10 converts between Gregorian dates and noon JDNs. UTC display, EOP dates, deep-space SGP4 and the three `time.julian.*` formulas use the same adapter. TLE import and both propagation paths reject day 366 in a common year. A fractional ordinal rounded to another date fails conversion to a mission epoch.
- JD changes its integer at noon. The UTC convention cannot encode a leap-second label ([NAIF](https://naif.jpl.nasa.gov/pub/naif/toolkit_docs/C/req/time.html)). MJD equals JD − 2,400,000.5 ([USNO](https://maia.usno.navy.mil/information/eo-values)). STKCraft chooses nearest with ties to even at nine decimal places, using one integer step of 86,400 ns. An ordinary label may round across noon or midnight. Use ISO UTC for leap seconds and exact TAI nanoseconds for replay.
- Read `knowledge.status` → `modules.time.julian` over MCP. The audit binds the shared adapter and both registry packages to the three formula records. The host theorem `Stkcraft.module_julian` proves the 43,200 ns error bound, ties, carry and JD–MJD difference for integer days and ordinary instants. It does not prove calendar conversion, the UTC policy, Rust correspondence or SGP4.

### P2dw · F2 / S1 proof inputs and decisions

Use `knowledge.status.modules.formal` to identify the reviewed provider, then `knowledge.search` for the formula ID. For `stats.covariance.psd` keep an invalid encoding separate from a finite, non-PSD result. For `sensor.fov.conic` the half-chord identity concerns real unit directions. Preserve the open execution obligations in both cases. Data quality, service availability and permission to transmit cannot be inferred from a theorem.

### P2dv · H4 / H5 probe accounting

`stkcraft_modules::access` owns search identities, sampling limits, line-of-sight conventions and geometry counters. The producer and timeline reader call `stkcraft_compute_api::timeline::evidence::checked_probe_usage` to check search and geometry relationships. For full event replay call `checked_access_events` with an independently retained digest.

Preflight endpoints, interior grid points, subdivisions and refinements consume one budget. A final regular instant coinciding with the stop on the TAI nanosecond grid counts once. Coincident probes resolve the mounts and any tracking targets but have no direction. Each line-of-sight constraint counts separately. Multiple range-rate filters reuse one projection. A bare satellite can lack a velocity direction, so the record can only constrain the range and consistency of explicit aperture counts. `Stkcraft.module_probes` covers counting a fixed multiplicity for each noncoincident observation in a Boolean list.

### P2du · H4 shared access and timeline evidence

The engine and offline replay use `stkcraft_compute_api::timeline::evidence`. Probe counts select an ordered list of formula IDs and input digests from the built-in registry. Adaptive search and an explicit range-rate filter can both use the range derivative. It appears once even when both apply. Timing uses TAI nanoseconds. Only a detected crossing has a crossing radius.

For a single track, supply an independently retained context digest, epoch and analysis range to `checked_access_events`. Inconsistent counts, stale digests, duplicate references and changes in order invalidate replay. Keep the original file and recompute from the authorized project. Self-consistency establishes neither provenance nor event completeness or numerical accuracy.

### P2dt · G2 / H4 shared local angles

Access search, AER reports and WGS84 velocity headings use GeoCalc 0.2.18 through `stkcraft_modules::horizontal`. Callers keep east, north, up order. Only the angle query assigns north to X, east to Y and up to Z. Positive azimuth turns from north toward east and positive elevation points up. See the [ENU relationships](https://gssc.esa.int/navipedia/index.php/Transformations_between_ECEF_and_ENU_coordinates) and [AZ/EL conventions](https://naif.jpl.nasa.gov/pub/naif/toolkit_docs/C/cspice/recazl_c.html). No extra rotation, light time or refraction is applied.

- Keep the existing numerical cutoffs of 16 and 64 binary64 machine epsilons on the horizontal fraction for sightlines and velocities respectively. A vertical vector has no azimuth, zero speed has no direction and a pole has no prescribed heading. Use km, km/s and radians at this boundary. The formula library retains angular and radial rates and rescales very small components by powers of two before projection.
- Match `modules.geometry.localHorizontal` to the corresponding field in `access.geometry`, `aer.geometry` or `lla`. Unsampled reports omit the binding. Refresh previous context digests. Access replay rejects a missing or incompatible model when local elevations were sampled. A digest alone cannot establish provenance.
- Evidence inputs include the adapter source and GeoCalc package identity. MathLib4 covers unit direction in `aer_unit`, planar velocity decomposition in `planar_rates` and normal-foot motion in `foot_rates`. Inverse branches, floating-point error, singularity policies and STK agreement remain open.

### P2ds · Bind original OPM messages to mission states

`Engine::handoff_spacesafety_pair` accepts `PairInput::Opm` or `PairInput::Matrices`. Existing `handoff_spacesafety` callers keep the matrix entry point. Both paths share revision checks, state evaluation, the PSD check and per-pair authorization. Never retry rejected messages as raw matrices.

- Supply an `OpmInput` per object. The trusted host obtains the expected external ID and SHA-256 from an independently reviewed source record for each state. Never infer them from the submitted messages. Require distinct IDs. Hash the original UTF-8 bytes including line endings. A digest alone cannot establish trust.
- Exact local replay accepts the OPM 3.0 KVN and XML subset. Match ID, scene name, Earth ICRF state and covariance frame. Use `formats::timecode` to match UTC, TAI, TT or GPS at the exact TAI nanosecond. Require numeric equality for every position in km and velocity in km/s. No fitting or tolerance. Reject TDB, frame epochs and unsupported extensions. The format layer retains `REF_FRAME_EPOCH` separately from the state epoch.
- Check both objects before confirmation. Keep original documents, digests and external IDs out of the delivered values. MCP exposes `modules.safety.covarianceCheck.opm.review` for discovery only. Independent service and physical calibration remain unverified.

### P2dr · OPM covariance exchange

The KVN and XML adapters share `stkcraft_formats::ccsds` numeric validation. [CCSDS 502.0-B-3 §3.2.4](https://ccsds.org/Pubs/502x0b3e1.pdf) governs the state and ordered lower triangle. [505.0-B-3](https://ccsds.org/Pubs/505x0b3e2.pdf) describes XML exchange. A missing block remains absent. An explicit block requires exactly 21 values including measured zeros. Check `Opm::covariance_frame()` before using the matrix. An explicit `COV_REF_FRAME` is retained in `extra`, otherwise the state frame applies. The labels are kept as supplied. This does not rotate a covariance.

Writers emit X_DOT, Y_DOT, Z_DOT and the corresponding covariance names. The readers recognize the former VX, VY and VZ forms and reject duplicate aliases. Supported units use km and s with products determined by the row and column. Mismatches and underflow to zero fail. An old zero-filled export cannot prove the original field presence. Use the original source. This subset does not validate full XML schemas or authorize disclosure. Match the object, state, frame and epoch separately and keep the S1 review.

### P2dq · Shared binary64 decoding

F2 and S1 share the Rust decoder with both Kepler certificate paths. Each consumer keeps its input domain. `knowledge.search` exposes the finite-field scaling theorem, the integer pivot criterion and the remaining execution obligations. Roll back the host, provider pin and generated evidence as a unit.

### P2dp · Covariance elimination across all pivots

F2 and S1 retain the same formula ID. Read the new theorem via `knowledge.search` and check the pinned proof bundle. Each integer update in the mathematical recursion preserves the required equivalence. Rust execution, physical uncertainty and the external service require separate verification. Restore the matching host, proof package and evidence records together for rollback.

### P2do · Planetary inputs for detached projects

H4 and H5 use the existing managed loader via `ProjectSources::open_with_planetary_base` on native hosts. After authorization, a host can explicitly require a local absolute directory. Match the selected Earth entries of the managed catalog to the DE440s and naif0012 names and SHA-256 values from the reviewed force model before reading kernels. The engine verifies the bytes and installs both or returns an error. Project documents and queries do not select files. The existing `open` remains available without these inputs.

For replay, pin the ordered digest from `kernel.list` on every `kernel.state` call. P1b defines the independent [JPL component comparison](superpowers/plans/2026-12-21-mission-foundations.md). All paths use the same test-only external reference reader in `tests/support/de440.rs`. Do not infer state coverage from the presence of the pair.

### P2dn · Shared project queries

H5 clients use `stkcraft_compute_api::PROJECT_QUERIES` as the ceiling for this project interface. Intersect it with the authorized session and use engine schemas. Every entry must be read-only, available on the service and described by read-only MCP. Other local tools do not automatically enter this list. An engine rejection before MCP task creation carries the same class as the inline call. Completed jobs and transport failures have separate delivery rules. Live cross-service acceptance remains open.

### P2dm · Offline provider review

`cargo xtask assembly` exports registered pins. Run `cargo xtask assembly --verify <directory>` against the following eight local files. Consume output only on success. The export then includes `providerReview` with verified filenames, scoped record count and count of algorithms without full proofs. Missing, changed or incompatible inputs prevent export.

- Obtain the original bytes at each public `providerPins` entry's `changelog` commit. Use `time.CHANGELOG.md`, `geometry.CHANGELOG.md`, `formal.CHANGELOG.md`, `environment.CHANGELOG.md` and `safety.CHANGELOG.md`. Each file is limited to 2 MiB. The first level-two heading starts with the registered version, optionally in square brackets. Use `referenceVersion` for safety. The provider `changelogSha256` covers raw bytes. Only the host bilingual logs use newline normalization.
- Supply the two original Cargo archives for time and geometry as `<package>-<version>.crate`, each up to 32 MiB. The verifier checks the locked digest without unpacking or executing them.
- Supply the reviewed `scoped-v1.json` bundle or export it separately with `cargo xtask lean --export-bundle <new-file>`. This command reuses existing formula and scope checks. It never invokes Lean, contacts a network or checks deployments or authorization. Keep private version history and evidence in the private project.

## P2df · H4 shared TLE settings

- `stkcraft_modules::propagation` owns model identifiers, integrators, HPOP fields, defaults and validation. `stkcraft-astro` owns computation. Existing Rust imports remain available. Both `HpopOptions.step_seconds` and `HpopConfig.step_s` use seconds. The stored field remains `stepSeconds`.
- `OrbitSource::tle_model()` reads stored settings. `resolved_tle_model()` supplies effective settings for computation, state identity, properties and commands. Selecting HPOP from the sidebar uses the project defaults of degree 4, RK4 and 10 seconds. Explicit settings keep their values.
- `knowledge.status.modules.geometry.tlePropagation` exports model names and settings. Two-body output uses `twobody`. Parsers still accept `two_body` and `two-body`. Serialized enum spellings are unchanged. See the [P2df verification record](superpowers/plans/2026-12-21-mission-foundations.md).

## P2de · Shared SGP4 propagation for H4

- `stkcraft-astro` owns both branches. Prepare a model once with `Sgp4::from_tle`. Inspect recovered mean motion, period and resonance with `info()`. Query `state_km(minutes)` in any order using signed minutes from the TLE epoch for geocentric TEME position and velocity in km and km/s. Rebuild when the TLE changes. Existing `propagate` uses this path. `Tle::sgp4_position_eci` remains near-Earth only. Preserve type 4 elements on input. Ordinary SGP4 rejects them during initialization.
- Both branches use `orbit.sgp4.initl` from `stkcraft-mathlib` with WGS-72. A recovered period of at least 225 minutes activates deep-space terms. The deep-space module owns lunisolar perturbations and resonance. Drag and TEME state evaluation are shared. Each resonance query allows up to 10,000 full 720-minute steps and one fractional remainder. Excess work returns an error.
- `knowledge.status.modules.geometry.sgp4` describes the interface. The existing theorem covers positivity of the initialization denominator only. Recompute historical deep-space results, particularly resonant orbits. See [P2de for data sources, replay and limits](superpowers/plans/2026-12-21-mission-foundations.md).

## P2db · Zonal terms and degree-two gravity for H4

- `stkcraft-mathlib` owns first-order J2 secular terms and degree-two gravity. Each propagation derives the TLE elements once. `j2_secular_rates` gives perturbations of the ascending node, argument of perigee and mean anomaly in rad/s. Add the unperturbed mean motion once when advancing mean anomaly. See [MIT 12.540, lecture 5, slide 14](https://ocw.mit.edu/courses/12-540-principles-of-the-global-positioning-system-spring-2012/2e7e22888dd18714ed32cbd3a592c520_MIT12_540S12_lec5.pdf#page=14). Retain the existing truncated J4 correction. The internal instantaneous Keplerian velocity excludes derivatives of the secular angles.
- HPOP degree 2 calls `j2j4_acceleration` with unnormalized J2 and zero J3 and J4. The output in km/s² includes central gravity. The existing TEME equatorial approximation remains. Degree 0 and the degree 4 and 8 EGM96 paths use separate models.
- `knowledge.status.modules.geometry.zonalGravity` lists available formulas. `stateContext.sources[].zonalGravity` identifies the part applicable to the selected configuration. The references do not establish the truncated correction, integration or mission accuracy. See [P2db for replay conditions](superpowers/plans/2026-12-21-mission-foundations.md).

## P2da · Elliptic orbits and reference frames for H4 and G2

- `Tle::mean_orbit` converts [TLE mean motion](https://celestrak.org/NORAD/documentation/tle-fmt.php) in revolutions per day to rad/s, a two-body semimajor axis in km and a period in minutes. Orbit summaries, two-body and secular propagation and branch selection for near-Earth and deep-space propagation use this conversion. Nonpositive, nonfinite or unrepresentable results fail. Legacy scalar getters return NaN on error and the project omits the summary. New Rust callers should handle the `Result`.
- `Tle::position_eci` extracts TEME position in km from `propagate(TwoBody)` at minutes after the TLE epoch. Mean elements depend on [the generating propagation model](https://celestrak.org/columns/v04n05/). Treat this as a two-body diagnostic. SGP4 and SDP4 retain their generalized equations. Two-body and secular state evaluation rejects angles at or above 2⁵² turns in magnitude. Smaller inputs still require independent accuracy assessment.
- The preview retains the [JPL short-range fit](https://ssd.jpl.nasa.gov/planets/approx_pos.html), its date limits and the TT approximation. The Earth row represents the Earth-Moon barycenter, introducing an origin offset in geocentric previews. Position evaluation needs only the root and rotation. It introduces no assumed solar GM or instantaneous Keplerian velocity. The angles of `frames::active_zxz` follow the matrix factors left to right, in radians. The factors act right to left on column vectors. Planetary positions, nominal IAU spin and binary PCK share the operation while preserving their own bases, directions and time arguments. The obliquity rotation lives in `frames`.
- `knowledge.status.modules.geometry.elliptic` identifies the Rust providers. State evidence and discovery share `ELLIPTIC_STATE_FORMULAS`. The planetary fit references only the solver and rotation. See [P2da](superpowers/plans/2026-12-21-mission-foundations.md) for checks and proof scope.

## P2cz · Binary PCK orientation for G2 and H4

1. `kernel.load` with `expectedKind="binary-pck"` requires an independent file SHA-256. CLI and MCP hosts pass `--binary-pck` and `--binary-pck-sha256` together. Verified loading retains the original handle and shares SPK block verification up to 4 GiB. Path-based in-memory snapshots have a 32 MiB limit. Source paths remain local.
2. The host owns [PCKR02](https://naif.jpl.nasa.gov/pub/naif/toolkit_docs/FORTRAN/spicelib/pckr02.html) type-2 record selection and reads. Search files and segments in reverse load order by frame class and epoch, including the last endpoint. Skip uncovered epochs. A different base, corrupt record or unsupported type in a winning segment must fail without falling back to a lower priority segment.
3. The three angular series in [PCKE02](https://naif.jpl.nasa.gov/pub/naif/toolkit_docs/FORTRAN/spicelib/pcke02.html) reuse GeoCalc 0.2.18 `spk.records.chebyshev_record`. Retain the original 3-1-3 order, radians and derivatives per TDB second. Remove whole turns of the third angle only for the rotation using the GeoCalc convention. Reject absolute turn counts of 2⁵² or more. `frames::pck_axes_to_base` reuses the active Z-X-Z factorization of `frames.rotation.perifocal` and `frames.rotation.quaternion`. The descriptor selects the base. No assumption of ICRF is made.
4. Discover the API via `knowledge.status.modules.geometry.binaryPck`. For `kernel.orientation`, `body` is the PCK frame class ID and `frame` the base frame ID. The scalar-first quaternion maps class to base, the inverse of [PCKMAT](https://naif.jpl.nasa.gov/pub/naif/toolkit_docs/FORTRAN/spicelib/pckmat.html). `kernel.state` and `kernel.orientation` share `expectedKernelSetSha256` validation. MCP never exposes paths or a kernel loading tool.
5. [Native type 3](https://naif.jpl.nasa.gov/pub/naif/toolkit_docs/C/req/pck.html) may have unequal intervals and its last three series represent body-axis angular velocity. Native types 3 and 20 and big-endian formats remain unsupported for orientation. Use `BinaryPck::parse_legacy_fixed_degrees` explicitly for untagged fixed-length degree fixtures. Project formats are unchanged. Recompute previous orientations from the original files. See [P2cz in the main plan](superpowers/plans/2026-12-21-mission-foundations.md) for proof and replay scope.

## P2cy · T2, G2 and H4 spacecraft clocks and kernel directories

1. Pass a negative NAIF spacecraft ID, original SCLK bytes and independently retained SHA-256 to `stkcraft_ephem::spice::Type1Clock::load`. The limit is 1 MiB per text kernel. One data block may define several clocks. Require complete assignments with explicit type 1 and time system. Reject appended or repeated variables and mixed ID signs. The old `Sclk` supports only the original fixed-frequency format.
2. STKCraft-time 0.2.10 handles [NAIF SCLK](https://naif.jpl.nasa.gov/pub/naif/toolkit_docs/C/req/sclk.html) partitions, coefficient selection and continuous encoded ticks in both directions. Direct TDB clocks use the SCLK alone. TDT clocks additionally require a pinned LSK. Check the UTC policy and all five parameters before applying the provider’s UNITIM convention. Retain fractional ticks at the [SCT2E](https://naif.jpl.nasa.gov/pub/naif/toolkit_docs/C/cspice/sct2e_c.html) and [SCE2C](https://naif.jpl.nasa.gov/pub/naif/toolkit_docs/C/cspice/sce2c_c.html) boundaries. SPK retains its declared implicit ET model.
3. For the original little-endian [CK descriptor](https://naif.jpl.nasa.gov/pub/naif/toolkit_docs/C/req/ck.html) reader, the host supplies the open file and explicit source binding. Retain ND=2, NI=6, segment order, angular-rate flag, ticks and TDB seconds past J2000. The NI=5 test path remains separate. P2ea extends the small-file reader and adds native pointing.
4. MCP and Skill describe the Rust interface through `knowledge.status.modules.time.spacecraftClock` without accepting kernel contents or paths. Endpoints do not establish continuous pointing. Native CK pointing remains unavailable. Lean scope is unchanged. See [P2cy in the main plan](superpowers/plans/2026-12-21-mission-foundations.md) for inputs and checks.
5. `spacecraftClock.evidence` identifies `scientific_evidence` on the matching time provider. Send only `{"algorithm":"sclk"}`. The [time theorems](https://github.com/spacelibres/STKCraft-time/blob/6bf24b632d9e8889a73df5fca00e5ee97fa6dd06/formal/TimeProofs.lean#L412-L427) cover real inversion within one fixed segment with nonzero rate and scale (`sclk_segment`), integer partition translation (`sclk_partition`) and quotient and remainder for a positive radix (`sclk_radix`). Segment choice, floating-point rounding and the full conversion need separate checks. `certified` stays `false`.

## G2 geometry contract

- Keep the open, verified handle. Pass only the chosen record or window to GeoCalc. The host owns coverage, segment priority and axes. Use GeoCalc `ChebyshevSelection` for types 2 and 3 with closed descriptor coverage. Use `window_start` for types 9 and 13. Choose the preceding bracket at even-width exact nodes and the later node at odd-width ties. Verify raw components on complete files. Reject extrapolation, malformed directories and nonfinite outputs.
- Use WGS84 axes from stkcraft-math. Adapt the provider’s longitude-first inverse to host latitude, longitude and height. Reject non-unique equatorial normals before calling the solver. The proof digest includes the GeoCalc release and package checksum.
- See [P2ce](superpowers/plans/2026-12-21-mission-foundations.md) for replay conditions. SCI-027 stays open. No external data is sent.
- [P2ci](superpowers/plans/2026-12-21-mission-foundations.md) delegates site conversion to GeoCalc. `BodyId::surface_axes_km` supplies both rendering and state resolution with the equatorial and polar radii. Earth uses WGS84. Other bodies use their reference ellipsoid when available, with an explicit catalog sphere otherwise. Longitude increases from +X toward +Y. Latitude follows the normal, as does signed height in km. No terrain or general triaxial model is implied.
- Both scene and engine use `Scenario::surface_state_body_fixed`. Facilities, targets and facility-mounted sensors have zero velocity in their owner's axes. The state remains unavailable without a rotation model. `stateContext.sources[].surfaceReference` identifies model, axes and forward formula evidence. Reading stored coordinates in `object.subpoint` leaves the projection formula list empty.

## E1 and E2 atmosphere service

1. The host verifies the approved recipient and the SHA-256 of the SpaceEnv executable including its embedded coefficients. Read `spaceenv_workflow` and `spaceenv_capabilities` in one session and pass them to `stkcraft_modules::atmosphere::SpaceEnv::discover`. Require matching version, tools and status. The host must check the pin independently. Discovery grants no access.
2. `Engine::hpop_with_spaceenv` runs a read-only Earth TLE experiment using the current revision, target state identity and explicit EOP. The target is relative to the scene epoch. Integration starts at the TLE epoch, possibly before scene start. Supply traceable drivers for each trial position and review the revision, object, exact inputs, service, expiry and remaining budget each time. Include repeated epochs, rejected steps and reverse propagation. Send only the tool name and numeric arguments with their mode tags. Keep project information, hashes, credentials and raw states local.
3. NRLMSISE-00 requires WGS84 geodetic height from 0 to 1000 km, geodetic angles in radians, UTC ordinal day and seconds, local apparent solar time, previous day's observed F10.7, centred 81-day mean and Ap. Never substitute mean solar time. Reject unrepresentable leap seconds. Use only GTD7D including anomalous oxygen for drag. The US1976 subset separately requires geometric height from 0 to 70 km with a host-verified datum. Both tools take metres. See the [model definitions](https://github.com/spacelibres/STKCraft-SpaceEnv/blob/3598e1e0c0ab8f4e7b79a3b7e34ae9b3c6c11902/docs/MODELS.md).
4. Assume wind-free corotation. Compute ITRF relative velocity once through `frames` and rotate physical acceleration back to TEME as a vector. Abort on incorrect model, echoed inputs or density. Offline replay matches each request and checks a SHA-256 covering the provider, model, EOP, orbit inputs, driver identities, prediction flags, ordered samples and output state. Retain original evidence for replay.
5. Ordinary `drag:true` selects the legacy exponential profile and spherical height. All project drag uses scenario orientation with half a second of support beyond each end. Standalone `propagate` uses the zero EOP approximation. Existing projects remain readable. Recompute results with drag or RKF45. See [P2cf](superpowers/plans/2026-12-21-mission-foundations.md) for MCP evidence and limitations. Production host authorization, cross-client replay and independent accuracy checks remain under I1, H5 and H6.

### P2dl · E2 historical activity

- GFZ `nrlmsise00.gfz.observed.v1` · Fobs / Ap / ap
- Pass [GFZ JSON](https://kp.gfz.de/en/data) and independently reviewed SHA-256 digests to `GfzArchive::open`, at most 2 MiB each. No path handling or network calls. Require previous-day Fobs and a complete 81 UTC day centered mean of observed flux in sfu. Never substitute adjusted values. Forty future days are required, so this route is retrospective.
- Daily mode uses definitive Ap. History also needs the current and 19 preceding definitive three-hour ap values, in half-open UTC bins. Keep the current and three preceding values and average eight each at 12–33 and 36–57 hours of lag. No interpolation or forecast fill. See [P2dl](superpowers/plans/2026-12-21-mission-foundations.md) for sources and reproduction.
- `Stage::gfz_forcing` prepares inputs locally. The host supplies a simultaneous apparent solar Greenwich hour angle in west-positive radians with a source digest and prediction flag. Each call still needs approval. The replay digest binds the selected files and solar source. `modelPins.gfz` identifies the input policy only. Ordinary state provenance marks `dragDensityModel` as `unverified`.

### E1 registered inputs and authorized samples

`knowledge.status.modules.environment.samples` describes the shared entry and physical limits. Availability depends on the owner's standalone service. Follow the [SpaceEnv MCP contract](https://github.com/spacelibres/STKCraft-SpaceEnv/blob/3598e1e0c0ab8f4e7b79a3b7e34ae9b3c6c11902/docs/MCP.md).

1. The host verifies the executable and inputs against a trusted independent manifest. Pass the executable digest, selected product, registration ID, file SHA-256 and same-session discovery results to `Dataset::discover`. Reject duplicate IDs across categories, missing tools, invalid ranges and changed digests. Recheck the registration in every reply.
2. The trusted host calls `Engine::sample_spaceenv`. Review the account, project revision, recipient, inputs, echo policy and expiry locally before each single-use grant. Send only the tool name, registration ID and model arguments. Keep project and object names, credentials, paths, state evidence and internal TAI epochs local.
3. `Sample::Magnetic` and `object.subpoint` share one projection. Use the original stored coordinates for surface objects and the mission snapshot, explicit EOP and WGS84 inverse for orbital objects. Require a defined longitude and epoch. UTC ordinal day starts at one. Decimal years start at midnight on January 1. Return the geodetic north, east, down components and magnitude in tesla for the internal field only.
4. Exact matching is the default. Only explicit, locally approved `FieldEcho::AdjacentBinary64` permits the service to echo an adjacent binary64 number for continuous field inputs. Never cross year, pole or model boundaries or move a zero. Retain the original in `request.arguments()` and actual inputs in `InternalField.evaluated`. This option has no effect on atmospheric or radiation requests.
5. `Sample::Spectrum` takes an independent source digest, historical L, B/B₀ and MeV thresholds. Geocentric distance, modern B/Bmin and IGRF cannot supply these inputs. Enforce the actual map nodes and service limit of at most 256 energies. Require both differential endpoints in range. Preserve order, duplicate energies and missing states. No geographic mapping, dose or current observations are implied. See [P2cg](superpowers/plans/2026-12-21-mission-foundations.md) for evidence.

## F2 portable proof evidence

1. The proof provider maintains the eight pinned inputs under `formal/` and the scoped statements in `Stkcraft/Scientific.lean`. Run `cargo xtask lean --export-bundle target/scoped.json` with the reviewed source tree and pinned Lake cache. The output must be new. The exporter runs the full local Lean audit and checks existing evidence before emitting a digest. Retain that SHA-256 separately.
2. The exchange format `stkcraft.mathlib4.scoped.v1` uses compact UTF-8 JSON with sorted keys and one final LF. The limit is 512 KiB. `sources` maps fixed names to LF-normalized text and its SHA-256. `claims` follows declaration order and includes formula ID, theorem, statement, scope, outstanding obligations and axioms. The Lean version and mathlib revision apply to every claim.
3. On the receiving side run `cargo xtask mathlib --check-bundle <file> <reviewed-sha256>`. The checker reads data only. It neither extracts paths nor invokes Lean. It requires the audited claims and recomputes the existing Rust bindings using the supplied source bytes. A matching digest alone is insufficient. The host retains the formula implementation, tests, dependencies, constants, output certificates and timeline checks. The default offline check uses the pinned provider package.
4. Use `knowledge.search` for individual scopes. Neither an offline match nor the bundle establishes full algorithm correctness. Changing a theorem requires a reviewed proof run and corresponding evidence update. An import cannot rewrite the registry or authorize a provider.

### P2cr · Verification from an independent checkout

1. The provider owns the eight source inputs, scoped theorem statements and generated JSON. The pinned `stkcraft-mathlib4` 0.1.0 package exposes `SCOPED_V1_JSON` and `SCOPED_V1_SHA256` to Rust verification tools. Keep the reviewed digest on the consumer side. The solver has no dependency on this crate.
2. In the host, run `cargo xtask lean --provider <checkout> --export-bundle <new.json>`. Before compilation the same check used for offline import binds each claim to the host's existing records. This mode forbids `--write-evidence`. Compile only the captured, normalized sources in a fresh directory. If the host lacks a local cache, set `STKCRAFT_LAKE_PACKAGES` to the absolute directory of operator-provisioned pinned packages. Never take build scripts, libraries or cache paths from a bundle.
3. Compare the export with the reviewed JSON and repeat the F2 offline check without local proof sources. Compare exact certificates separately in the host. See P2dg for version control. See the [verification record](superpowers/plans/2026-12-21-mission-foundations.md).

### P2cx · F2 package verification

An independent Rust consumer read `SCOPED_V1_JSON` offline from the local 0.1.0 candidate and checked it against a separately retained digest. A fresh Lean 4.7.0 audit of the independent checkout using the P2cr command verified 48 scoped claims and six exact output certificates. All 76,230 bytes of the export matched the package, with SHA-256 `0f8676560e56509fe2c27192c164180d52b19ecf91fe0420b7822e1d0aeb359d`. Appending one byte failed verification. Proof scope and release status are unchanged.

### P2cs · Historical timelines and current evidence

Verify the archive, project revision, sources, formula bindings and output context separately. A valid file digest cannot refresh a stale formula binding. Preserve the archive and recompute from the authorized project and verified sources. Use the fresh source set digest for differences and offsets. Compare windows, membership, selection and totals, then review changes to evidence separately. P2ct consolidates archive and project pins, source binding and the scientific comparison in `tests/support/timeline_replay.rs`. The engine and proof tool both use it in tests. Only the latter needs the read-only MCP adapter in `xtask/src/proofs/archives.rs`. See the [verification record](superpowers/plans/2026-12-21-mission-foundations.md).

## P2cj · H4 call sites

Locate the call site by capability. Check its inputs, provider and remaining host responsibilities before migrating a caller. The inventory covers the paths inspected so far. H4 still needs cross-host replay of existing projects and live authorization checks.

| Domain | Host call site | Host responsibilities and reuse rules |
|---|---|---|
| Time | `crates/time/src/epoch.rs`, `lsk.rs`, `spice_model.rs`, `crates/frames/src/finals.rs`, `crates/ephem/src/spice/clock.rs` | Keep the mission epoch, daily data provenance and prediction policy. Reach the time provider through `LskLeap::from_delta_at`, `DailyUt1`, `Type1Clock` and `SpiceTimeModel`. Never duplicate month parsing, leap data, UT1 interpolation or ET iteration in clients |
| Geometry | `evaluate_record` and `evaluate_states` in `crates/ephem/src/spice.rs`, `BinaryPck::orientation_at`, `frames::pck_axes_to_base`, `crates/mathlib/src/formulas/frames.rs`, `Scenario::surface_state_body_fixed`, `BodyState::from_translation` | Check segment coverage, source axes, body and rotation. GeoCalc evaluates selected records, converts coordinates and extracts quaternions. Use `latitudinal_km` for rendering directions only. Normal latitude requires a separate calculation |
| Environment | `Engine::sample_spaceenv`, `Engine::hpop_with_spaceenv`, `crates/astro/src/propagator.rs` | The host authorizes each trial and integrates the trajectory. The service owns models and coefficients. Never report a local approximation as a service result when drivers are missing |
| Formal evidence | `bind_audit` in `xtask/src/proofs.rs` and `cargo xtask mathlib --check-bundle` | Bind Rust code, dependencies and specific outputs locally. UI and MCP read proof scope from the knowledge pack |
| Space safety | `Engine::handoff_spacesafety` in `crates/engine/src/safety.rs` | Prepare and review paired states and covariances under a single-use permit. Keep the handoff local pending S2. No remote submission or duplicate propagation |
| Projects | `Service::route` in `apps/stkcraft-server/src/service.rs` and `Scenario::from_json_bytes` / `ProjectSources::open` | The private host checks access and revision before read-only computation. The scenario library parses the project. Keep identity checks and storage out of UI, tools and compute libraries |

**Local I1 and I2 checks**. A shared Rust contract limits list and save replies to project ID, name and revision. External file references must match their recorded digest placeholders. File contents still require independent verification. Temporary accounts exercised a web rename on the archived ISS project. The shared desktop reader reopened revision 3 with the same analysis start. Tests also covered stale revisions, account isolation, revocation and foreign file paths. Local routing tests do not cover installed applications, production sign-in or public network transport.

## P2cl · Shared project loading

1. Use `Scenario::detach_source_paths` on a copy for exchange. Reject incoming paths or mismatched placeholders. OEM and GM placeholders identify content and cannot select working-directory files.
2. The host checks authorization and revision and chooses local inputs independently. `Engine::from_project_snapshot` accepts one OEM satellite and one daily EOP file. Multiple OEM satellites require the explicit P2cp list. These compatibility APIs leave GM detached. Select GM and CIO through P2cq. Missing data preserves the model, digest and prediction policy.
3. The archived ISS check compared five results from the same revision through the local web, desktop read-only and MCP interfaces. See the [verification record](superpowers/plans/2026-12-21-mission-foundations.md). Production identity, packaged applications and end-to-end acceptance remain open below.

## P2dc · Reading one revision across hosts

- Official web, desktop, Rust and MCP clients select a project together with its revision. A check on a selected project verifies only that revision and returns no project names. Fetch the list during project selection or an explicit refresh. The private service owns credentials, session checks and persistence.
- Switching revisions requires a fresh compute snapshot. Never automatically apply old tickets, results or unsaved edits to a newer revision. Obtain a new link from the project page if a download link has no revision. Workspace concurrency counts distinct projects. Repeated edits to one project consume no additional slots.
- Hosts must check authority before reading and before returning results. See the [local regression](superpowers/plans/2026-12-21-mission-foundations.md). Online validation is still pending.

## P2cn · Project revisions and local handoff

1. Stored projects have positive revisions. Text uses decimal digits without a sign or leading zeros. Creation may use `0`. Project views, computation, saves and desktop downloads share this rule. Duplicate or inconsistent download revisions cannot select a document.
2. The private host opens the pinned project revision for the current account. Each covariance belongs to a state from this specific load. Review covers the recipient, ordered objects, ICRF states at one TAI instant and both complete covariances. Revocation, a new revision, deletion or cancellation prevents delivery.
3. The local Rust call returns only the numerical `EarthIcrfPair`. Operator UI, production identity, remote receipt and encounter results need separate acceptance. There is no new network transfer path. Never cache a local decision as authorization for a later network request.

## P2co · G2 attitude and local axes

- Analytic and SPK ephemerides supply translation independently. `BodyState::from_translation` assembles attitude and nominal spin and fails if orientation is unavailable. Earth uses `EarthRotation::Equinox` with default EOP. Supply measured EOP explicitly through the frames API.
- Use the shared `stkcraft-frames` entry points. Derive NED from `enu_matrix` as north, east and negative up. Matrices multiply column vectors on the left. `rotation_quaternion` calls GeoCalc, checks unit length and all three basis images and rejects invalid matrices. `stkcraft-math` owns matrix primitives and quaternion multiplication.
- Read `modules.geometry.attitude` and `modules.geometry.localAxes` and resolve their formula IDs for [proof scope](formal-methods.md). Attitude uses wxyz with nonnegative scalar. Signs may flip near half turns. The existing `compose` arrays still use xyzw and require explicit reordering.

## P2cp · H4 multiple OEM sources

1. The authorized Rust host calls `Engine::from_project_sources(scene, ProjectOems::BySha256(&files), eop)`. Each entry pairs a lowercase SHA-256 with an absolute local path. Never derive paths from object names, order, documents or tool requests. The old API delegates to the same loader. A single unlabelled path cannot select among multiple OEM satellites.
2. The scenario crate owns digest syntax and the `MAX_OEM_SOURCES` limit. Reject duplicate digests, invalid path syntax and lists over 16 before file access. Open only referenced entries. Verify each complete identity once, keeping distinct interpolation policies separate. Missing, changed or mismatched data disables only dependent objects.
3. Store paths in the session. Rechecking, renaming and undo/redo preserve selections. Save and export protect selected OEM and daily EOP paths. Replacing a project clears the bindings. Client requests cannot select host files.

## P2cq · H4 session inputs and verification

1. After authorization, the Rust host supplies OEM, daily EOP, text PCK selections and an optional native CIO directory to `ProjectSources::open`. Both legacy APIs delegate to this loader. Keep selections in the session, protect them from save/export and drop them on project replacement. A project, command or MCP call cannot grant file access.
2. The scenario library limits GM to 32 bindings and four PCKs. Select files by lowercase SHA-256. A verification reads each path once and checks the digest, body variable and binary64 bits in km³/s². Bind the result to the full identity including the declared dynamical convention, document revision and engine session. Background reports may reuse a current verification. TDB-scaled element states remain unavailable.
3. Only the saved CIO policy uses the three pinned IERS tables with the daily file. Use the existing frame loader and `eop.load`. Missing or invalid data preserves the selected policy and disables dependent operations. Neither switch models nor infer missing observations. See [replay scope](superpowers/plans/2026-12-21-mission-foundations.md).

## P2cu · H4 opening a project and restoring daily EOP

1. Desktop, CLI render and report, MCP startup and the compute service use `Engine::open_native_project` for trusted native files. Only the host may add a local daily file at startup. Reject a project path that cannot be represented losslessly in UTF-8. An explicit user edit still goes through `eop.load`.
2. With a daily file, stage the project separately. Check its saved SHA-256, rotation model and prediction policy before switching projects. Failure preserves the old session and history. Success advances the scenario revision once and leaves no undo step. The session protects the daily path even if the file changes. Clients must read a new snapshot instead of inferring a revision.
3. For remote or detached projects the authorized host still uses `ProjectSources::open`. Both entry points use `restore_project_eop`. When a table is unavailable the detached snapshot retains independent calculations. Never pass uploaded content to the native file loader or solicit local paths in tool requests.

## P2cv and P2cw · Local environment replay

- **E1.** With the registered standalone SpaceEnv process, local checks covered the internal field and a historical radiation spectrum. Missing spectrum values stayed missing. Project authority and the exact request were reviewed for each call.
- **E2 and H4.** A ten-second RK4 run used an archived ISS TLE, a pinned EOP table and the P2cf test drivers. Four density requests were reviewed separately. The two midpoint requests had equal times and different heights. With the provider stopped, a desktop session replayed the browser session’s recording in memory at the same project revision. The request sequence, provenance digest and final state matched. Changed inputs, a different project or a stale revision were rejected.
- **Limits.** Test callbacks supplied approval. Fixed drivers do not describe measured activity. These checks cover local host behavior only. Live sign-in, operator review, cross-machine replay and independent accuracy remain open.

## Work breakdown and order

18 deliverables cover two items per domain and six integration items. Use the dependency column for ordering and keep previously verified paths until prerequisites are met. Linked status applies only to the specified capability.

Owner keys match `knowledge.status.modules`. The `host` rows belong to STKCraft integration. Run `cargo test -p xtask --bin xtask module_assembly` to check IDs, ownership and prerequisite order against the Chinese plan.

Run `cargo xtask assembly` to export the bilingual tables compiled into this build as one UTF-8 JSON document. Reference work by `id` and filter by `owner`. The `stkcraft.assembly.v1` schema reports `workspaceVersion`, `planRevision` and `updated` separately. In table order, `items` lists direct prerequisites in `requires` and bilingual `deliverable` and `status` text. Both `itemCount` and `countsByOwner` count deliverables only. Do not infer hours, progress percentages or live authorization from the text. Consume the complete output only after a successful exit.

H4 requires H3's independent Cargo replay. Each prerequisite must precede its consumer and every item must lead to H6. Export fails on a revision, ID, owner or dependency mismatch between languages. Descriptions and evidence still require human review.

| ID | Owner | Requires | Deliverable and exit test | State |
|---|---|---|---|---|
| H1 | host | None | Module gateway and Cargo layer checks including aliases, targets and development dependencies | Linked. P2dk checks both histories. P2dm verifies provider evidence offline |
| H2 | host | H1 | One static directory for engine, read-only MCP and Skill with no user data | Linked |
| T1 | time | H1 | Remove hand-maintained leap data and UTC algorithms. Replay all historical transitions, origin and error boundaries | Linked |
| G1 | geometry | H1 | Replace spherical conversions in camera and non-Earth sensor paths. Check poles, zero and invalid inputs | Linked |
| F1 | formal | T1 | Audit integral origin shift, fractional remainder, round trip and range in Lean | Stkcraft.module_epoch checked |
| H3 | host | T1, G1 | External Cargo consumer checks state, time and direction with pinned LSK and DE440s | Replayed |
| T2 | time | T1, F1 | Migrate equivalent parts of `time/spice_model.rs` and `frames/finals.rs`. Check ET inverse and derivative, missing EOP and predictions. Preserve distinct models | UT1, implicit ET and external LSK dates linked and replayed. See P2ck. P2cy integrates type-1 SCLK. P2dx shares Gregorian day numbers and ordinal validation. P2dy shares Bulletin A UT1 and forecast support. P2dz shares TLE epoch decoding and decimal ticks P2ee checks the ET request and both epoch limits. P2ef checks original-domain replay. |
| G2 | geometry | G1, T2 | Migrate equivalent `ephem/spice.rs` evaluations and frame transforms. Retain file verification, block reads and axes guards. Compare per-type position and velocity | Integrated four SPK types, WGS84, owner-fixed sites and attitude. See P2ce for windows, P2ci for sites and P2co for orientation. P2cz covers binary PCK type 2. P2ea integrates CK snapshots and checked directions  P2ed checks the CK clock window and output axes. P2ef checks original-domain replay. P2eg guards against rate drift. P2eh audits history assumptions. P2ei Check text constants in one reader. |
| E1 | environment | H2, T1 | Authorized service discovery, validate tools, coefficients, axes, time and model domains. Reject missing inputs | Local atmosphere, two coefficient sets and four maps verified. P2cv checked per-call review. See I1 for online authorization |
| E2 | environment | E1, G2 | Supply model-specific density samples to `astro/propagator.rs`. Check drag units, relative velocity, missing inputs and replay. Keep the legacy exponential approximation distinct from NRLMSISE | P2cf checked the atmosphere interface. P2cw checked per-stage review and offline replay across local sessions. P2dl checked GFZ observed drivers |
| S1 | safety | H1 | Independent service boundary. Reuse mission states and the CCSDS covariance field order. Reject incomplete, mismatched and unauthorized pairs | Local contract tested. P2dr checks OPM completeness in both encodings. P2ds binds both originals to one mission snapshot |
| F2 | formal | F1 | Import pinned independent evidence by formula ID, source hash and axioms, then remove duplicated local theorems | P2dg consumes the pinned 0.1.0 package. Duplicate proof inputs removed. P2dp extends the covariance claim in 0.1.1. P2dq verifies finite field scaling in 0.1.2. P2ea checks the separate CK integer theorems in 0.1.5. P2eb adds the separate real quaternion identities in 0.1.6  P2ed checks the CK clock window and output axes. P2ee checks the ET request and both epoch limits. P2ef checks original-domain replay. P2eh audits history assumptions. P2ei Apply the two ordered search lemmas. |
| I1 | identity | H2 | Official login and project grants on both hosts. Test denial, revocation, isolation and minimal responses privately | P2dc verified local denial, revocation and empty responses to single-project checks. Live verification pending |
| I2 | identity | I1 | Shared listing, open, save, revision precondition, conflicts and cross-host recovery with account isolation | Local isolation, conflicts and reopening tested. P2cn unified revision syntax. P2dc verified downloads across hosts and successive revision changes. Live verification pending |
| S2 | safety | S1, G2, I1 | Verify the service and transport with the private host. Check covariance definiteness, approach time, miss distance and probability against independent references. No parallel propagation | Local definiteness tested in P2cm and per-request local review in P2cn. Service and result checks await I1 |
| H4 | host | H3, T2, G2, I1 | Retain orchestration and data loading in hosts. Inventory callers, remove duplicate models and replay legacy projects | P2cj mapped six routes. P2cl and P2cp unified single and multiple source loading. P2co unified attitude assembly. P2cq covers GM and CIO binding. P2ct replays two projects through Rust and MCP. P2cu unifies native opening and daily EOP restoration. P2cw replays an atmosphere experiment. P2cy unifies DAF directories. P2cz shares the kernel set check for state and orientation. P2da unifies TLE diagnostics and analytic orbital geometry. P2db shares J2 secular terms and degree-two gravity. P2de unifies SGP4 and corrects deep-space resonance. P2df shares TLE configuration and readback. P2dh corrects degree 4 and 8 gravity and pins the model. P2di shares lunisolar forces, pressure and source digests. P2dt shares the local angle adapter. Awaiting I1 and full replay. P2ef checks original-domain replay. P2eg guards against rate drift. P2eh audits history assumptions. P2ei Share read-only text constant queries. |
| H5 | host | H4, E2, S2, I2 | Replay one authorized project on desktop, Web, CLI and MCP. Compare provenance, values and errors | Waiting |
| H6 | host | H5, F2 | Pin compatibility, migration and rollback records. Require layers, CI, proof, license and independent science review | Waiting |

## Verification

- `cargo xtask layers` checks direct Cargo edges. Reviewing equivalent handwritten algorithms still requires source inspection.
- `cargo test --manifest-path crates/time/Cargo.toml` selects the local adapter despite the identical package names. `cargo test -p stkcraft-modules --no-default-features` tests minimal dependencies.
- `cargo xtask ci` checks hosts, WASM and knowledge. `cargo xtask lean` separately verifies scoped theorems. STK accuracy and whole-algorithm proofs remain unverified.
