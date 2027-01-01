# STKCraft changelog

Every verified internal iteration is recorded here. Version components mean major product milestone / intermediate milestone / internal iteration. A record does not imply publication; formal releases require separate human acceptance. See [version policy](versioning-and-changelog.md) and the [Chinese record](../../CHANGELOG.md).

Versions 0.1.0–0.1.5 were retrospectively recorded from git on 2026-11-09. Actual versions are preserved; missing iteration numbers and releases are not invented.

## [0.1.156] - 2027-01-01

### Changes

- P2fd · 2027-01-01 · FF12 / F5 · Read and write STK interval lists. Access accepts seconds from a file or scenario epoch and quoted UTCG pairs.

### Migration

- P2fd · Projects still store TAI minutes from the scenario epoch. Check nanosecond round trips on import. The original document and optional data strings stay outside the project.

### Validation

- P2fd · Synthetic tests cover the 2016 leap second, adjacent nanoseconds, a 60 ms outage, different epochs and malformed files. Reopen both encodings to compare instants.

### Limitations

- P2fd · Exchange covers times only. Pointing and display attributes are ignored. Access commands accept 1–128 pairs. Live STK interoperability remains unverified.

## [0.1.155] - 2026-12-31

### Changes

- P2fc · 2026-12-31 · F5 / F7 · Split access at availability and downtime boundaries on either endpoint. Filter each resulting window by duration. The web UTC clock follows the 3D toolbar and labels near the right edge open inward.

### Migration

- P2fc · Existing tracks without temporal filters retain their behaviour. New tracks require a compatible reader. Clone Rust TrackFilters explicitly to avoid implicit copies of interval lists.

### Validation

- P2fc · Verified a 60 ms outage with a 120 s step and a split SGP4 pass against one-second sampling. An independent Rust client matched 17 timeline windows with access reports. Verified save and reload, MCP, and label bounds at widths of 390, 1024 and 1440 pixels. Lean checks integer interval relations only.

### Limitations

- P2fc · Simultaneous geometry only. Light time, external interval files and daily recurrence remain unsupported. Duration uses the detected edge estimates. STK numerical agreement remains unmeasured.

## [0.1.154] - 2026-12-31

### Changes

- P2fb · 2026-12-31 · F5 / F7 · Constrain directed access by azimuth and Sun ground elevation. Use local north at sites and projected inertial velocity at spacecraft.

### Migration

- P2fb · Existing tracks keep their filters. Tracks with angle limits need compatible readers. Ground solar bounds default to DE440s. If older replies fail verification against the three refreshed direction and rate input fingerprints, recompute from the original project.

### Validation

- P2fb · Tested both reference frames and hidden sectors against independent Cartesian calculations, including a solar crossing with pinned DE440s and LSK. Reopened a saved track, matched ten historical sample windows across access, timeline and reports, and rejected stale filters. Lean checked the real interval lemma and all 50 scoped records.

### Limitations

- P2fb · Geometric angles use simultaneous states. No refraction, light time or completeness guarantee. Matched STK accuracy remains unmeasured.

## [0.1.153] - 2026-12-30

### Changes

- P2fa · 2026-12-30 · F5 / F7 · Evaluate six lighting conditions per endpoint on the access solver clock with a common solar source.

### Migration

- P2fa · Existing projects without lighting retain their behaviour. Projects saved with `filters.lighting` require a compatible reader. The default requires verified DE440s and LSK. Analytic preview is explicit.

### Validation

- P2fa · Compared four sunlight, eight penumbra and five umbra intervals across access, timeline and access reports using the historical sample and DE440s. Checked horizon contacts independently for a synthetic equatorial site. Tested both endpoints, project reload, MCP, web and desktop. Lean checked real inequalities. The full algorithm remains unproved.

### Limitations

- P2fa · Satellite occultation uses a spherical Earth. Surface sites use the local geometric horizon. Refraction and terrain are excluded. Brief grazing events may be missed. STK accuracy is unmeasured.

## [0.1.152] - 2026-12-30

### Changes

- P2ez · 2026-12-30 · F5 / F7 · Share a Rust interval validator and three lighting lanes across Web and desktop with the existing 3D clock.

### Migration

- P2ez · Project format and analysis permissions stay unchanged. DE440s and LSK verification remain the default. Low precision preview requires explicit selection.

### Validation

- P2ez · Desktop pointer and web regressions covered standalone playback, chain overlays, source changes, invalidation and closing. An independent Rust consumer captured both desktop languages and the browser with all three lanes visible at 390×844. Two isolated web builds matched. STK accuracy remains unmeasured and brief grazing events can be missed.

### Limitations

- P2ez · Earth occultation only. Sampling can miss brief grazing events. Numerical agreement with STK remains unmeasured.

## [0.1.151] - 2026-12-30

### Changes

- P2ey · 2026-12-30 · F5 / F7 · Add Earth satellite sunlight, penumbra and umbra intervals using the mission snapshot and shared radiation pressure shadow geometry.

### Migration

- P2ey · Project storage is unchanged. Require pinned DE440s and LSK by default. Select low-precision preview explicitly.

### Validation

- P2ey · An independent Rust consumer matched 21 intervals across SDK, commands, MCP and CSV for a 12-hour Vanguard case with pinned DE440s and LSK. Lean checked the angular contact inequalities.

### Limitations

- P2ey · Spherical Earth and geometric Sun. Lunar occultation and atmosphere are excluded. Sampling can miss short events. Numerical parity with STK remains unmeasured.

## [0.1.150] - 2026-12-30

### Changes

- P2ex · 2026-12-30 · N7 · Plan, measure and replay position and velocity differences against pinned CCSDS OEM nodes. Reclaim the current Lean build on success and error while retaining explicit evidence exports and pre-existing directories.

### Migration

- P2ex · Local verification only. No project format or permission changes.

### Validation

- P2ex · Reproduced the unavailable command on 0.1.149. Both public 00005 TEME nodes passed a recheck at 10⁻⁶ km and 10⁻⁷ km/s. Replayed 10,081 same-engine nodes over seven days each for SGP4 and J2 for coverage only. Reproduced a leaked build directory after a failed source copy.

### Limitations

- P2ex · Operator-declared reference. STK measurements and numerical parity remain unverified.

## [0.1.149] - 2026-12-30

### Changes

- P2ew · 2026-12-30 · F15 / H4 / I2 · Compute saved Chains on an authorized project. Switch complete, continuous and sampled paths between the layered timeline and the 3D scene. Both clients share the report projection.

### Migration

- P2ew · No change to project storage. The read-only project query set grows from 12 to 13 with chain.access. The paired host still checks the account and revision. Browsers retain node filtering on older hosts without this capability.

### Validation

- P2ew · Reproduced a missing standalone Chain view and missing server task on 0.1.148. Checked same-name views, corrupt projections, expiry, handovers, track reordering and 1014 frame comparisons between clients. Exercised a local test session in Chrome at four viewport sizes. Verified lane toggling, seeking and closing the timeline. Two independent builds produced identical WASM, loader and icon files. Negotiating an older MCP version clears task support.

### Limitations

- P2ew · The browser requires both anchors in view and is read-only. Editing remains local. Event accuracy and numeric parity with STK remain unverified.

## [0.1.148] - 2026-12-30

### Changes

- P2ev · 2026-12-30 · F15 / H4 · Draw all available strands or the selected continuous or sampled path in 3D and on the ground map, including PNG export.

### Migration

- P2ev · View commands are session-only. Project files, default command responses and hosted permissions stay unchanged. Local chain.access accepts the optional cursorOffsetNs string with durationOrder.

### Validation

- P2ev · Reproduced an unrelated ISS segment being displayed for a selected GPS route on 0.1.147. Checked shared links, a later window on the same path, endpoint exclusion, map wrapping, row controls and the pinned ISS task.

### Limitations

- P2ev · Lines show connectivity within the supplied windows. Map wrapping provides no geodesic distances or propagation delays. Event accuracy, pixel rendering and numerical comparisons with STK remain unverified.

## [0.1.147] - 2026-12-30

### Changes

- P2eu · 2026-12-30 · F15 / H4 · Add optional fixed-step sampling to duration routing, with a choice to insert every strand boundary. Report expired display time and missed coverage separately. Give the scene model warning a contrasting surface in both themes.

### Migration

- P2eu · Omit sampleStepNs to keep the 0.1.146 response. With durationOrder set, supply a positive decimal nanosecond string and optionally includeStrandEdges. Project storage and hosted permissions are unchanged. Rust literals and exhaustive patterns for DurationRoute need its new sampling field.

### Validation

- P2eu · Reproduced rejection of the new parameters in 0.1.146. Verified 4096 masks, both policies, optional edge replay, the pinned ISS MCP task, both themes and the scoped Lean cell lemma with axiom audit.

### Limitations

- P2eu · The sample grid begins at the analysis start. It operates on solved windows and cannot recover an event missed by the link solver. Event accuracy and STK comparisons remain unverified.

## [0.1.146] - 2026-12-30

### Changes

- P2et · 2026-12-30 · F15 / H4 · Route by remaining strand duration. Record the candidate order, source window, continuous handovers and restarts. Color the floating timeline by strand.

### Migration

- P2et · Project storage is unchanged. Omit durationOrder to preserve the previous chain.access response. Set longest or shortest to include routing. Hosted tool permissions are unchanged.

### Validation

- P2et · Reproduced the unknown parameter on 0.1.145. Lean 4 and mathlib4 checked remaining-duration order and the step bound for longest-first coverage on integer ticks. Checked all 4096 masks on three paths and four ticks. The two language examples matched local read-only MCP. An external Rust check found 5418.28125 seconds of coverage for both policies with zero and one handover respectively.

### Limitations

- P2et · Instantaneous switching with no retargeting, setup costs, signal delay or bandwidth. The theorem assumes valid windows and legal choices. Orbit accuracy and whole-program correctness remain unverified.

## [0.1.145] - 2026-12-30

### Changes

- Trace singular and plural kind labels, icons, navigation paths and undo history decisions at DEBUG level. Record language, type, static translation, icon, path length and allowlisted command IDs. Omit project object names.

### Migration

- Retain the 0.1.144 chain definition and P2es interface. No change to numerical models, permissions or project format.

### Validation

- Reproduced missing label records in 0.1.144. Verified individual English and Chinese label records for chains and satellites, history decisions, path privacy and behavior after removing the log sink.

### Limitations

- This check covers the named functions. Project-wide trace coverage remains unverified. The chain time window proof does not cover orbit accuracy.

## [0.1.144] - 2026-12-30

### Changes

- P2es · 2026-12-30 · F15 / H4 · Store directed chains with physical endpoints and per-link filters. Compute simultaneous access along each strand and report the union and gaps across strands.

### Migration

- P2es · Optional chains in schema 14. Older readers reject projects containing chains. Rust callers must handle the new Chain variant of ObjectRef and ObjectKind. Removing a referenced endpoint also removes its dependent chains.

### Validation

- P2es · Reproduced the missing create command on 0.1.143. Verified the two-link result against timeline intersection, project round trips, deletion, undo and invalid definitions.

### Limitations

- P2es · At most eight physical connections with line of sight. No repeated nodes, network throughput, light-time delays or independent STK measurements. Algorithm refinement remains unproved.

## [0.1.143] - 2026-12-30

### Changes

- Share project verification and source matching across engine, browser and proof tests. The two MATM filters can exchange positions when evidence changes. Each keeps its own windows, total duration, edges and operands.

### Migration

- Preserve archived bytes and independent digests. Recompute current results with the original ISS OEM, IERS inputs and verified projects. The project format, runtime and service permissions are unchanged.

### Validation

- Reproduced 21 browser failures and eight proof replay failures on 0.1.142. Tested two filters with the same endpoints, compared seven new Rust and read-only MCP responses byte for byte and checked rejection of stale digests and altered sources.

### Limitations

- Archived cases require local pinned inputs. Integer interval proofs do not establish orbit accuracy, event completeness or measured STK equivalence.

## [0.1.142] - 2026-12-30

### Changes

- Trace object names by byte length, kinds, parent presence and length, RGB, counts and lookups at their own DEBUG boundaries. Clarify the origin of an explicit elevation filter in directed group access.

### Migration

- Retain the 0.1.141 project extension and P2er interfaces. No numerical model changes.

### Validation

- Reproduced missing records, then checked each accessor for all five types, unsuccessful lookup, name privacy and per-function bounds.

### Limitations

- Extra checks on 0.1.140 and 0.1.141 both found 21 failing web archive tests and 8 failing proof replay tests. Both produced the same seven result digests for the latter. Original archives and acceptance criteria remain intact. STK oracle accuracy remains unmeasured.

## [0.1.141] - 2026-12-30

### Changes

- P2er · 2026-12-30 · F4 / F5 / H4 · Constellations retain ordered member IDs and reuse the timeline solver for directed access to any, all or at least N members at once.

### Migration

- P2er · Optional constellations in schema 14. Projects without groups keep their structure. Older builds reject projects with this extension. Rust callers must handle the new ObjectRef and ObjectKind variants. `TreeRow.body` now returns `Option<BodyId>` and is absent for a constellation.

### Validation

- P2er · Reproduced the missing create command on 0.1.140. Verified project round trips, deletion and undo, invalid memberships, both directions, equality to explicit timeline results, desktop selection, web filtering, MCP and generated Skills.

### Limitations

- P2er · Each query accepts 1 to 8 explicit members. Nested constellations, multi-hop chains and an STK oracle comparison remain open.

## [0.1.140] - 2026-12-30

### Changes

- P2eq · 2026-12-30 · G2 / F2 / H4 · Add primary RIC and NTC coordinates, projected inertial velocity differences and sampled rates on the actual TAI grid to `object.relative`.

### Migration

- P2eq · Opt in with `orbitalFrames: true` in the local read-only command. Keep the project format, default results and authorized tool set unchanged.

### Validation

- P2eq · Reproduce rejection of the new field. MathLib4 0.1.16 checks the planar rotation and unequal-step secants. Pin 50 scoped claims. All 91 CLI checks passed including normally ignored cases.

### Limitations

- P2eq · Analytic rotating-frame rates are unavailable. Sampling error, finite precision and STK comparison remain open.

## [0.1.139] - 2026-12-30

### Changes

- P2ep · 2026-12-30 · G2 / F2 / H4 · Query relative Cartesian states, range, signed range rate, right ascension, declination and their local rates from two simultaneous mission states. Reuse the sampling contract for classical elements.

### Migration

- P2ep · New read-only object.relative tool for local projects. Both sources and the TAI grid stay attached to the result. No project storage or account permission change.

### Validation

- P2ep · Reproduced the missing command and the negative-axis range sign error. Verify the seven MathLib4 0.1.15 identities, both endpoint orders and unsupported inputs. All 90 CLI integration tests passed with the normally ignored tests enabled.

### Limitations

- P2ep · Earth-owned objects with inertial ICRF, GCRF or J2000 axes. No signal delay, aberration, refraction or visibility decision. Velocity projections need not differentiate a propagated ephemeris. No STK accuracy or floating-point proof claim.

## [0.1.138] - 2026-12-30

### Changes

- P2eo · 2026-12-30 · G2 / F2 / H4 · Use GeoCalc to recover classical osculating elements from satellite states. Single epochs and series share the same state, GM and provenance. MathLib4 0.1.14 supplies seven real conic claims.

### Migration

- P2eo · Read-only object.elements accepts a single time or ordered TAI minutes. A verified TT-scaled Earth GM is required. Project storage and restricted session permissions stay unchanged.

### Validation

- P2eo · Reproduced the missing command. Check analytical states, element recovery, time ordering, singular angles, source changes and read-only MCP.

### Limitations

- P2eo · Earth satellites on ICRF, GCRF and J2000 axes only. Osculating values cannot serve as mean TLE elements. Real identities leave floating-point behavior, propagation accuracy and STK parity unverified.

## [0.1.137] - 2026-12-30

### Changes

- P2en · 2026-12-30 · G2 / F2 / H4 · Pin GeoCalc 0.2.23 and share one standalone conversion across physical queries and local decimal checks. Compare several central bodies in a single read-only request.

### Migration

- P2en · Single-body kernel.constants is unchanged. Supply compareWith and the ordered kernel digest for comparisons. Completeness is optional. Wrong file headers, dates and oversized data lines no longer qualify as standalone PCK input.

### Validation

- P2en · Reproduced rejected batch requests and incorrect acceptance of an FK header in the direct library. Check both pinned kernels, per-field priority, invalid overrides, missing fields, stale digests and results through MCP. All 269 release tests passed with ignored tests included. Lean replayed 48 scoped claims and checked all 399 kernel components.

### Limitations

- P2en · X, Y and Z remain distinct. No dynamical convention or gravity model is inferred. Native and standalone pool bits can differ. Local rounding evidence does not establish parser correctness, physical accuracy or STK parity.

## [0.1.136] - 2026-12-30

### Changes

- Keep one successful desktop executable and one raw WASM module. Discard temporary Cargo output after local builds and verification, reusing one directory across all stages of a single CI run.

### Migration

- Use `cargo xtask build` and `cargo xtask build --wasm` for stable outputs under `dist/local/latest`. Project formats and component pins are unchanged.

### Validation

- Built the desktop executable and checked its version. Built the web module and checked its header. Regression coverage includes replacement, failure preservation, overlap, unexpected directories and cleanup after checks. Shortened the verification path after three Ubuntu screenshot tests could not locate the shader in Cargo's per-unit layout.

### Limitations

- Browser bindings and packaging are separate. Direct Cargo invocations and the outer xtask bootstrap use their own caches. Abrupt termination can leave an occupied directory that requires inspection.

## [0.1.135] - 2026-12-29

### Changes

- P2em · 2026-12-29 · F2 / G2 / H4 · Pin MathLib4 0.1.13. Reuse standalone PCK parsing to check original GM and radii tokens against binary64 words per file digest. Assembly, MCP and the Skill share six declarations.

### Migration

- P2em · Add local cargo xtask lean --pck and decimal64Sha256. Preserve project formats, GeoCalc 0.2.18 and runtime selection.

### Validation

- P2em · Reproduced three failures on the previous host covering a missing proof, stale digest and missing MCP metadata. 21 targeted tests and 18 assembly items passed. Reproduced the default Lean depth failure at 128 bytes. Bound depth to 2048 in the local witness input and checked ties, subnormals and length boundaries.

### Limitations

- P2em · Pair checks cover bounded nonnegative decimals only. File parsing, Rust correspondence and physical accuracy remain unproved. No new full algorithm proofs or STK measurements.

## [0.1.134] - 2026-12-29

### Changes

- P2el · 2026-12-29 · F2 / G2 / H4 · Pin MathLib4 0.1.12 and expose eight finite-grid declarations through assembly, MCP and the Skill. Compile the packed decoder before the geometry audit.

### Migration

- P2el · Refresh the formal revision, changelog and binary64Sha256. Existing projects, GeoCalc 0.2.18 and numerical policy remain unchanged.

### Validation

- P2el · Reproduced the missing proof and metadata checks. Lean checked 293 supplied rational and word pairs in a separate run. The integer checker rejected 19 differing candidates.

### Limitations

- P2el · Decimal extraction, overflow handling, Rust correspondence and physical accuracy remain unproved. No new complete algorithm proof or STK measurement.

## [0.1.133] - 2026-12-29

### Changes

- P2ek · 2026-12-29 · G2 / F2 / H4 · Bind seven planetary constant statements from MathLib4 0.1.11. Distinguish source priority and value conditions in assembly, MCP and the Skill.

### Migration

- P2ek · Update the proof revision, changelog digest and pckConstantsSha256 for offline assembly. GeoCalc remains at 0.2.18. Saved projects and computed values need no migration.

### Validation

- P2ek · Regression tests reproduced missing source and metadata checks. Cover corrupt input, missing or swapped digests, theorem order and exact axiom sets.

### Limitations

- P2ek · Finite decoding, the ordered embedding of floating-point values and Rust correspondence remain unverified. No new complete algorithm proofs or STK measurements.

## [0.1.132] - 2026-12-29

### Changes

- P2ej · 2026-12-29 · H4 / I2 · Add stkcraft_mcp::serve_project for host-selected revisions. Filter the read-only tool catalog by the existing project query list and five static knowledge operations.

### Migration

- P2ej · Project hosts must switch from generic read-only serving to serve_project. Project calls to kernel.constants, kernel.orientation and object.subpoint are unavailable. General local sessions are unchanged.

### Validation

- P2ej · Reproduced the three extra tools on the generic pipe. Checked the exact 17 names, direct calls, tasks, protocol renegotiation and writer failure.

### Limitations

- P2ej · The host still owns grant and revision checks. No new scientific model, proof or STK measurement.

## [0.1.131] - 2026-12-29

### Changes

- P2ei · 2026-12-29 · G2 / H4 / F2 · Resolve GM and radii through one checked text PCK reader. Add host-pinned text PCK files and read-only kernel.constants to the local MCP interface.

### Migration

- P2ei · Use an explicit KPL identifier on the first nonblank header line. Files with no PCK assignments are rejected. Raw local inspection still allows file-local append. The project allowlist and saved format stay unchanged.

### Validation

- P2ei · Reproduced header misclassification, empty imports and truncated axes. Checked 625 synthetic precedence combinations, both pinned NAIF files, stale order and path omission. An independent Rust consumer verified nearest binary64 for 293 positive components. GeoCalc 0.2.18 differed on 19 GM values. ID 905 was rejected for zero GM.

### Limitations

- P2ei · The two ordered-search results cover absence and priority only. No combined pool, provenance certification, inferred dynamical convention or STK measurement.

## [0.1.130] - 2026-12-29

### Changes

- P2eh · 2026-12-29 · G2 / F2 / H4 · Pin eight independent CK query results in MathLib4 0.1.10 for priority, batch reversal under reset, gap endpoints and clock-rate sensitivity with a fixed derivative.

### Migration

- P2eh · Keep commands and saved projects unchanged. Update proof version, revision, source and changelog digests together. The host still uses released GeoCalc 0.2.18.

### Validation

- P2eh · Reproduce the previous rejection of smaller axiom sets. Match the audited set per theorem. Test wrong pins, order, missing entries, duplicates and unapproved axioms.

### Limitations

- P2eh · The current native sequence does not satisfy the reset assumption. Keep result pins and refuse changed replays. No complete implementation proof or STK measurement.

## [0.1.129] - 2026-12-29

### Changes

- P2eg · 2026-12-29 · T2 / G2 / F2 / H4 · Bind CK replay to the original result. After a gap traversal native CK6 can reuse a rounded clock rate. A source pin and time alone cannot reproduce every angular velocity.

### Migration

- P2eg · Preserve expectedResultSha256 inside replayParams. Initial queries need no result pin. A changed request or computed result returns stale_analysis. GeoCalc remains pinned at 0.2.18.

### Validation

- P2eg · Compare fresh readers in reverse order for both time inputs. Run pinned and unpinned queries in parallel sequences and compare each refusal with the actual observed difference.

### Limitations

- P2eg · The digest checks consistency and grants no access. Native reader semantics remain unchanged. Lost history cannot be recovered. No STK measurement or complete algorithm proof.

## [0.1.128] - 2026-12-29

### Changes

- P2ef · 2026-12-29 · T2 / G2 / F2 / H4 · Return source-bound CK replay arguments and a tick round-trip diagnostic. Reuse the positive common unit result in MathLib4 to detect tolerance excess hidden by rounded subtraction.

### Migration

- P2ef · Keep v2 pins, selection and project format. Add replayParams and a tick-only tickProjection. deltaExceedsTolerance now compares the exact distance of the two input ticks.

### Validation

- P2ef · Cover neighboring ticks projecting to the same ET, inverse partition overflow, stale sources and an excess of 2⁻⁵⁴ tick. Check original CLI arguments through read-only MCP.

### Limitations

- P2ef · Retain GeoCalc closed-window selection. Strict radius consumers must reject flagged hits. Replay requires binary64 precision and the original source. No whole-algorithm proof or STK measurement.

## [0.1.127] - 2026-12-29

### Changes

- P2ee · 2026-12-29 · T2 / G2 / F2 / H4 · Allow a CK request in TDB seconds past J2000 through the pinned type-1 clock. Check the clock round trip and matched epoch independently against the original request in exact binary64 units. Pin five more scoped MathLib4 0.1.9 results.

### Migration

- P2ee · Keep existing encodedTicks requests and v2 pins. Choose one time input. Only requestEtTdbSeconds accepts maxEtOffsetSeconds, which defaults to zero. No project format change.

### Validation

- P2ee · Compared 10,871 MRO and JUICE clock reference values by bits. Cassini ET produced 46 hits and 2 misses. All 32 tighter limits were rejected. Updated seven stale timeline replay expectations after matching their full digests against 0.1.126. Original archives remain pinned. No whole-algorithm proof or STK measurement.

### Limitations

- P2ee · A binary64 ET cannot encode every tick. In the pinned CK4–6 regression 168 of 27,384 nonnegative requests changed availability after projection to ET and back. Retain original ticks for exact replay. The epoch limit controls reported time separation only.

## [0.1.126] - 2026-12-29

### Changes

- P2ed · 2026-12-29 · G2 / T2 / F2 / H4. Keep zero tick tolerance by default. Allow explicit encoded tick windows and constant inertial frame changes through GeoCalc. Return the matched clock and its own epoch. Isolate rate-filtered searches so a previous call cannot change selection. Verify seven new CK window theorems from MathLib4 0.1.7.

### Migration

- P2ed · Renew the v2 source pin from kernel.list. Rust literals and exhaustive patterns for CkPointing must account for the request, output axes, offset and boundary flag. The request retains encodedTicks. Read matchedTicks for the actual attitude. No project file change.

### Validation

- P2ed · Reproduced order-dependent selection. Replayed 27,576 rows through read-only MCP. 17,776 hits match bitwise, 9,608 misses agree and 192 negative requests are rejected. Separate 48 rounded boundary cases within the hits. Whole-algorithm proof and STK parity remain open.

### Limitations

- P2ed · A conversion needs a single native inertial frame. Mixed rate records use two checked readers. Treat the returned time separately from the request. The window proofs cover two integer examples and exact mathematical hypotheses. No new upload or project permissions.

## [0.1.125] - 2026-12-29

### Changes

- P2ec · 2026-12-29 · G2 / T2 / H4. Share one immutable, host-bound CK between Rust, CLI and read-only MCP queries. Add `kernel.pointing`, an independent source digest and explicit rate selection. Keep the original TDB and TDT clock providers.

### Migration

- P2ec · Legacy Rust `CkState.angular_velocity_rad_s` now uses `Option<[f64; 3]>`. Match `Some(v)` before accessing components. A legacy type-3 fixture returns `None` and JSON `null` instead of fabricated zero rates. Native CK uses encoded ticks. No project migration. Recompute legacy type-3 attitudes after correcting stationary and sign-reversed interpolation and rejecting malformed time order.

### Validation

- P2ec · Reproduced absent command and false zero rates. Checked 24 Cassini endpoint probes, synthetic CK1 gaps and source errors. For CK4–6, 373 hits matched the frozen values bitwise and 291 misses matched. See the plan for excluded rows.

### Limitations

- P2ec · Single host binding, native frame, type-1 clock, zero tick tolerance. No cloud CK upload, mission attitude assignment, new algorithm proof or STK equivalence claim.

## [0.1.124] - 2026-12-29

### Changes

- P2eb · 2026-12-29 · G2 / F2. Pin MathLib4 0.1.6 and verify the seven real quaternion identities independently of the seven integer layout results. MCP and the Skill expose both scopes and the active CK policy.

### Migration

- P2eb · Refresh the pinned verification dependency and its changelog in offline evidence. GeoCalc stays at 0.2.18. No project or formula bundle migration.

### Validation

- P2eb · Reproduced missing MCP metadata. Verified both Lean inputs, source substitution rejection, audit order and axioms. Checked the exact unit rotation and three rejected scales. The strict check reports 48 algorithms without complete proofs.

### Limitations

- P2eb · No runtime rescaling. Binary64 correspondence, interpolation, full algorithm proofs and STK parity remain unverified.

## [0.1.123] - 2026-12-29

### Changes

- P2ea · 2026-12-29 · G2 / F2 / H4. Share CK snapshot evaluation and direction geometry through GeoCalc 0.2.18. Audit seven independent MathLib4 0.1.5 integer theorems. MCP and Skill distinguish descriptor coverage, actual pointing and proof scope.

### Migration

- P2ea · Refresh the proof and geometry inputs for offline review. Recompute conic and lunisolar records using the pinned package and the v2 sunlight model. Keep original projects. The 48-claim bundle and file format stay unchanged.

### Validation

- P2ea · Reproduced the big-endian rejection and missing CK proof metadata. Compared 184 descriptors, 1,104 encoded-tick queries and 24 Cassini endpoint probes from an external Rust consumer. Replayed 14 access tests and audited the Lean 4.7.0 axiom output.

### Limitations

- P2ea · Native pointing requires a verified image up to 32 MiB, exact ticks and matching frame. The integer proofs exclude binary decoding, Rust correspondence and pointing accuracy. GeoCalc SCI-025 remains open for repair. STK parity is unmeasured.

## [0.1.122] - 2026-12-29

### Changes

- P2dz · 2026-12-29 · T2 / H4. The time adapter decodes TLE epochs and recovers decimal ticks. Propagation no longer reads raw lines. MCP and Skill share the contract.

### Migration

- P2dz · Both import modes check epoch columns and retain legal space padding. Day 000 maps to the previous December 31. Correct signed fields, exponents and incomplete fractions before replay. Project format unchanged.

### Validation

- P2dz · Reproduced acceptance of signed years and rejection of day 000 on the previous build. An external Rust consumer checked 329,625 valid labels and 560,358 adjacent edits. The 666 Vallado states, lunisolar replay and Lean 4.7.0 axiom audit for `Stkcraft.module_tle_epoch` passed.

### Limitations

- P2dz · Two-digit years span 1957–2056. No pre-1972 TAI conversion. The integer proof excludes floating point, calendars, Rust and full SGP4. STK parity unmeasured.

## [0.1.121] - 2026-12-29

### Changes

- P2dy · 2026-12-29 · T2 / H4. STKCraft-time 0.2.10 decodes Bulletin A UT1. The time adapter owns UTC knots, leap-day support and UT1 forecast consent. Frames decodes polar motion. MCP and the Skill expose this boundary. Direct EOP validation records a source class and outcome with user labels omitted.

### Migration

- P2dy · Project and file formats stay unchanged. DailyUt1::interpolate now accepts observations only. Use window and value for the final midnight or an explicitly authorized forecast.

### Validation

- P2dy · Reproduced implicit predictions, duplicate oversized days and a leap interpolation outside admission limits. Checked 16 quality permutations, knots, adjacent nanoseconds and pinned IERS data.

### Limitations

- P2dy · Stkcraft.module_eop_support covers support and forecast permission. Input quality, floating-point accuracy and full Rust correspondence remain unproved. STK parity is unmeasured.

## [0.1.120] - 2026-12-29

### Changes

- P2dx · 2026-12-29 · T2 / H4. STKCraft-time 0.2.10 supplies Gregorian day numbers. UTC JD and MJD displays round directly from integer nanoseconds. TLE import and both SGP4 paths share ordinal validation.

### Migration

- P2dx · Stored TAI nanoseconds stay unchanged. Nine-place labels can change. Common-year day 366 and ordinals rounding across midnight fail. Keep exact epochs for replay.

### Validation

- P2dx · Reproduced a lost last digit at 43,201 ns after midnight in both the time library and engine. Added noon, midnight, leap-second, Gregorian cycle and TLE regressions. Lean 4.7.0 audited 48 scoped theorems and the display lemma. All 172,800 sampled instants passed both label checks in an independent Rust caller. Seven IERS/CIO and 14 event replay tests passed.

### Limitations

- P2dx · Stkcraft.module_julian covers integer rounding, carry and offset only. Calendar conversion, Rust correspondence and SGP4 remain unproved. STK parity is unmeasured.

## [0.1.119] - 2026-12-29

### Changes

- P2dw · 2026-12-29 · Pin STKCraft-MathLib4 0.1.4. The engine, MCP, Skill and knowledge pack share the scopes of the 21-word covariance decision and the unit-vector half-chord angle.

### Migration

- P2dw · Formula IDs and project files are unchanged. Rebind 48 records and refresh bundle and changelog digests. Upgrade official clients and service together.

### Validation

- P2dw · Lean 4.7.0 checked 48 propositions and their axioms. An independent Rust caller and the Lean model agreed on 4,762 constructed inputs. Host 0.1.118 rejected the unreviewed bundle.

### Limitations

- P2dw · Rust correspondence, statistical calibration, pointing and floating-point aperture boundaries require independent evidence. STK parity is unmeasured.

## [0.1.118] - 2026-12-29

### Changes

- P2dv · 2026-12-29 · Share the search budget, line-of-sight model and probe accounting across the Rust engine, desktop and Web replay. Check out generated knowledge with LF on all platforms.

### Migration

- P2dv · Keep the original fields. Retain inconsistent archives and recompute from an authorized project.

### Validation

- P2dv · Version 0.1.117 accepted 16 inconsistent records with recomputed digests in each of the fixed and adaptive searches. This version rejects all 32. An independent Rust client reproduced eight ISS contexts exactly and rejected each after increasing the line-of-sight count by one. All 14 pinned data tests passed. The Lean axiom audit included `Stkcraft.module_probes`.

### Limitations

- P2dv · Counts cannot establish actual execution, event completeness or numerical accuracy. GeoCalc remains at 0.2.16 without the correction for extremely small directions.

## [0.1.117] - 2026-12-29

### Changes

- P2du · 2026-12-29 · Share formula references, probe records and TAI boundary metadata between the engine and timeline replay in Rust. Document replay checks in read-only MCP and the Skill.

### Migration

- P2du · The project format and fields of valid records are unchanged. Keep inconsistent originals and recompute from an authorized project.

### Validation

- P2du · Reproduced acceptance of a rehashed record with a changed cone test count. The engine regression rejects ten inconsistent records and accepts the original solve. Checked boundary counts, radii, overflow and debug records.
- An independent Rust client compared eight ISS access cases on 0.1.116 and 0.1.117. The original contexts matched exactly. After removing the formula list contents and recomputing each digest, the old reader accepted all eight records and the new reader rejected all eight. All 14 access integration tests passed with pinned data.

### Limitations

- P2du · Checks cover recorded input relationships only. Retain a digest independently. Search completeness, floating-point accuracy and STK parity remain unverified.

## [0.1.116] - 2026-12-21

### Changes

- 2026-12-29 · Add Chinese and English desktop captures of Earth, timeline layers, ground tracks, access windows, orbit reports and Saturn. Credit the assets and document integration through `main`. The images illustrate the interface. No migration is required.
- P2dt · 2026-12-29 · Route access, AER and Earth-fixed velocity angles through GeoCalc. Preserve the separate sightline and velocity singularity rules. Correct direction and rate errors from subnormal components. Bind the adapter source and package identity.
- P2ds · 2026-12-28 · Bind two original OPM 3.0 messages to trusted IDs, SHA-256 pins and exact mission samples. Share the matrix and authorization checks. Publish local constraints in the Skill and MCP catalog.
- P2dr · 2026-12-28 · Share the OPM numeric reader across KVN and XML. Check covariance order and completeness under CCSDS 502.0-B-3, retain its frame and reject incompatible units and nonzero values lost to underflow. Expose the limits to MCP and the skill.
- P2dq · 2026-12-28 · Share `stkcraft_mathlib::binary64` between covariance validation and both Kepler certificate paths. Pin the common scaling proof from STKCraft-MathLib4 0.1.2 in the engine, MCP and skill. Limit decoder diagnostics to categories and conversion status. Check each function’s record limit and suppression count.
- P2dp · 2026-12-28 · Pin STKCraft-MathLib4 0.1.1 for the full integer elimination recursion in `stats.covariance.psd`. Update the engine, MCP, skill and formula catalogs together.
- P2do · 2026-12-28 · Add `ProjectSources::open_with_planetary_base` for an authorized host to verify DE440s and naif0012 together. Share a single external JPL reference reader across ephemeris and CLI tests.
- P2dn · 2026-12-28 · Share the authorized project query set in `stkcraft_compute_api::PROJECT_QUERIES`. Keep the engine rejection class during MCP task submission.
- P2dm · 2026-12-28 · Add offline assembly review with raw changelog digests for five public providers. Share one record across the engine, MCP, Skill and assembly export.

- P2dl · 2026-12-28 · Add pinned GFZ historical drivers for authorized NRLMSISE-00 trials. Select observed flux and definitive magnetic indices by UTC. Share the contract across engine, MCP, Skill and assembly export.

- P2dk · 2026-12-28 · Identify integration revisions within one product version via `knowledge.status.assembly`. Export the associated version and both changelog SHA-256 digests in `cargo xtask assembly`. Regenerate the version policy index and advance the knowledge pack from 119 to 120.

- P2dj · 2026-12-28 · Align five public component revisions and source records. Export immutable changelog links and verify time and geometry package digests.

- P2di · 2026-12-28 · Compute Sun and Moon attraction and solar pressure in stage TEME. Scale pressure by actual range and include a continuous penumbra. Use project orientation for drag at low gravity degrees. Align model identities and sources across the assembly manifest, states, MCP and Skill.

- P2dh · Correct 4×4 and 8×8 HPOP gravity. Restore missing zonals and replace the coefficient set with pinned ICGEM EGM96 data. Compute static attraction in fixed axes and rotate back to TEME using the project EOP policy. Share model and data identities across the work plan, MCP and Skill.

- Corrected a test that doubled carriage returns after a clean Windows checkout. Compare exported bytes for all four LF and CRLF combinations while retaining genuine revision mismatch rejection. No runtime, data or model change.
- Export component pins and check both plans against Cargo.lock. Pin STKCraft-MathLib4 0.1.0 by Git revision and digest and remove eight duplicate proof inputs. Cache the locked dependencies before offline use. Lean rechecked 48 scoped propositions and six output certificates. Complete algorithms remain unproved.
- Protect selected host inputs against hard-link aliases. Trace deep-space intermediates and repeat the 666-state comparison. Keep division guarded at the poles and for zero vectors and refresh Rust evidence digests. No project format change.
- Shared TLE model identifiers and HPOP settings. The sidebar uses degree 4, RK4 and 10 seconds by default. Readback includes effective defaults. Explicit settings and project encoding are unchanged. Rust emits `twobody` and accepts legacy input aliases. An independent Rust caller checked 60 states against read-only MCP.
- SGP4 shares WGS-72 initialization and TEME state evaluation across both branches. Fixed branch selection, half-day resonance and partial steps. Debug and release replay matched 666 public reference states within tolerance and rejected one invalid case. Recompute prior deep-space results. Ordinary SGP4 now rejects type 4 SGP4-XP inputs. Project files are unchanged. The proof covers only a denominator.
- `cargo xtask assembly` exports 18 deliverables from the bilingual plan after checking revisions, owners and dependencies. H4 now requires H3 independent replay. Every item must lead to final acceptance. Project files and runtime APIs are unchanged.
- Official hosts bind downloads and reads to the selected project revision. Repeated saves no longer exhaust workspace slots. Six successive revisions passed local replay. Reopen the project page to replace legacy download links. No format change or production deployment.
- Shared J2 drift across the J2 and truncated J4 models. HPOP degree 2 now uses the registered zonal force including central gravity. Reject overflowing precession rates and nonfinite velocities at the degree-two force boundary. A separate Rust project replayed 84 states and compared 36 states with read-only MCP. The project format is unchanged. Retain the original build for bitwise replay of earlier results.
- TLE summaries and propagators share `Tle::mean_orbit`. `position_eci` now reuses the two-body state and avoids returning unconverged positions at high eccentricity. The planetary fit, nominal attitudes and binary PCK use a common rotation entry. Independent numerical checks passed for 72 planar orbits and 48 fitted positions. Legacy scalar getters return NaN for invalid inputs. Prefer the checked Rust API and recompute earlier two-body diagnostics. The project format is unchanged. The planetary fit still uses the Earth-Moon barycenter as an approximation.
- Corrected binary PCK type 2 orientation that previously applied degree scaling and pole offsets. Reused GeoCalc record evaluation, frame rotations and kernel set checks. Compared 114 epochs against archived matrices and derivatives. Added read-only MCP `kernel.orientation` with optional host startup from an independently pinned file. Recompute earlier results from the originals. Untagged fixed-length degree fixtures now require `parse_legacy_fixed_degrees`. Native types 3 and 20 remain unavailable. Project formats are unchanged.
- Delegated type-1 spacecraft clock conversion to STKCraft-time 0.2.10. Unified SPK, binary PCK and CK directory checks and fixed SPK acceptance of reversed bounds. All 10871 clock references matched bit for bit. A separate Rust consumer checked 92 CK descriptors. Native support covers little-endian CK time endpoints only. Legacy fixed-rate clocks and project formats are unchanged. MCP now locates three existing clock theorems in the time provider. Their axiom dependencies passed review. Native pointing and the full floating-point implementation remain unverified.
- Assigned each of the 18 deliverables to a single owner using module names from `knowledge.status.modules`. Moved S2 after its prerequisite I1. Three Rust tests check ownership, dependencies and ordering in both plans. Recorded local per-stage sampling and offline replay. Online authorization and independent accuracy remain open. No runtime or file format changes.
- Desktop, CLI report and render, MCP and the compute service now share `Engine::open_native_project`. Fixed report errors exposing project paths and startup EOP restoration adding an undo step. Tests cover retaining the previous session on failure and one scenario revision on success. Clients must refresh the snapshot. The project format is unchanged.
- Shared project replay, archive pins and window comparisons between engine and proof tests. Repaired four command tests and rejected swapped difference digests across project ranges. With pinned data, 23 command parameter tests, three project snapshot tests and 49 verification tool tests passed. Existing projects and runtime interfaces are unchanged.
- Repaired seven historical timeline acceptance tests using shared Rust project replay. Retain rejection of stale evidence and compare recomputed windows with read-only MCP responses. All 47 verification tool tests passed. Lean checked integer claims for six results. Runtime protocol and project formats are unchanged.
- Added `--provider` to check host bindings before compiling a captured source tree from an independent proof checkout. Reject external evidence writes, empty files and malformed inputs. Verified 48 scoped claims and six exact output certificates. The local workflow remains available pending provider release. Whole algorithms remain unproved.
- Route authorized inputs through Rust `ProjectSources::open` with digest-selected GM text kernels and project-selected CIO tables. Prevent cross-engine reuse of GM checks and repeated reads of shared PCKs in a single summary. A separate consumer checked six ISS epochs, two GM bindings and missing tables. Legacy APIs and files remain compatible. TDB-scaled element states remain unavailable.
- Hosts can bind multiple OEM files by digest in portable projects. Keep the single-file API and project format. Enforce source limits on in-memory snapshots and protect host-selected OEM and daily EOP paths during save and export. A separate Rust consumer replayed two archived ISS encodings. Production authorization awaits verification.
- Share attitude assembly between analytic and SPK states and use GeoCalc for quaternion conversion. Reject invalid rotations and use a nonnegative scalar. Signs may change near half turns. Reuse ENU, NED and matrix primitives without project migration. A separate Rust consumer checked rotations, Earth frames and DE440s integration. Two scoped proofs were added. Whole algorithms remain unproved.
- Record shared project revision rules and per-request local review by the private host through the existing safety interface. Public libraries, project formats and scientific models are unchanged. Production identity and remote handoff still await verification.
- Check both six-dimensional covariances before authorization. Reject indefinite matrices and preserve valid singular inputs. A shared registry supplies the formula, proof scope and both catalogs. Independent principal-minor comparisons and Rust consumer tests passed. The project format is unchanged. Remote transfer remains disabled and the full numerical algorithm remains unproved.
- Share source detachment and snapshot loading for portable projects. OEM and GM placeholders cannot select relative files. Verified host-selected ephemeris and daily EOP bindings remain session-local. The project format is unchanged. Checked undo, redo, mismatches, five archived ISS results across interfaces and pinned IERS data. Production access and STK parity remain unverified.
- Independent Rust hosts can embed the read-only computation service. Hosts authorize each request and isolate project revisions. The interface rejects foreign snapshots and mutations. The standalone server still requires mutual TLS.

- Web/WASM combines the object list, Earth-fixed 3D viewport, inspector and docked timeline. Window selection, playback and object focus share one TAI cursor.
- The scene fills the workspace. Float, move or close the object tree, timeline and inspector independently, expand the timeline or focus the scene. Desktop and Web share Rust workspace state, window commands and placement. Web projects Earth, anchors and links into one rectangular view.
- Web Earth rendering now uses linear texture filtering with wrapping at the antimeridian. Checked the central ray against neighboring texels on the equator at both 0° and 180°.
- P2cd Delegate implicit ET, inverse epoch and dET/dTAI to stkcraft-time 0.2.10. Expose the model-specific MCP evidence query in the shared module catalog.

- P2ck Delegate external LSK dates to the time library and fix cross-block accumulation. Manual and managed paths share the mission time check. Short years, numeric tables without dates and offsets that round to whole seconds are rejected. Project format is unchanged. Checked a Gregorian cycle, all 27 split points and the existing ET replay digest. Lean verified time order across one-second changes.
- P2cj Record call sites and ownership for six domains in the assembly plan. Document local checks of minimal project replies, shared revisions and source placeholders. Live service and packaged application checks remain pending.
- P2ci Share the scenario library’s owner-fixed state across facilities, targets and facility-mounted sensors. Replace duplicate ellipsoid arithmetic with GeoCalc using WGS84, the selected spheroid or the catalog sphere.
- P2ch Add the F2 proof bundle. Rust exports scoped claims after a full Lean audit and checks them offline. The host binds implementations and output witnesses separately.
- P2cg Integrate E1 locally. Atmospheric, internal field and historical spectrum calls share discovery and single-use permits. Pin provider, coefficients and map digests and check epochs, axes, units, order and missing states.
- P2cf Add a standalone SpaceEnv 0.1.65 atmosphere interface. A trusted Rust host checks permission, EOP, drivers and density at each HPOP trial point. Correct drag units, corotation and RKF45 error control, short final intervals and step bounds.
- P2ce Complete G2. Delegate SPK record arithmetic and window selection and WGS84 transforms to stkcraft-geocalc 0.2.16 via stkcraft-modules. Fix directory size addition overflow and signed zero loss on a single edge. Types 2 and 3 check segment coverage and retain the original ET at rounded record edges.
- P2cc Derive the typed catalog, project and rendering identities from shared Rust definitions. Reuse WGS84 constants and the astronomical unit. Reject nonfinite displayed hosts during state matching.
- P2cb Route spacesafety through an independent service. Added a private host review interface for one pair of states and covariances. KVN, XML and handoff share one covariance order.
- P2ca Delegate Bulletin A UT1 interpolation between UTC midnights to STKCraft-time. Removed duplicate offset caching and interpolation. Frames retain polar motion, exact knots, prediction policy and file identity.
- P2bz Added a Rust gateway and work plan for six modules. The time library owns UTC and TAI conversion and leap data. GeoCalc serves camera aim and non-Earth sensor angles. Read-only MCP and Skill share discovery. Knowledge version 108.
- P2by Both 3D toolbars consume one Rust zoom and reset command table. Shared camera gestures, wheel units, short-axis framing and middle drag. Narrow toolbars wrap. The first model notice stays visible and the warning icon reveals the rest.
- P2bx Complete-list tooltips show the longest and shortest positive gaps and their original neighboring rows. Updated the engine, Rust interface, MCP, Skill and knowledge pack.
- P2bw The timeline reports span, total internal gaps and the longest and shortest intervals. Desktop and Web tooltips preserve original numbers through filtering and paging.
- P2bv Native and Web clients now share typed Rust schedule rows with original window and change numbers, solver minutes, TAI nanoseconds and clipping status. Track binding checks all sources, including empty and hidden tracks.
- P2bu Web schedules share the Earth workspace and playhead. The client checks original transitions, source, signed offset and optional paired filters before replacing the accepted result.
- P2bt The native timeline adds a read-only schedule lane with a signed TAI offset. It shares the 3D clock and keeps original window numbers, including clips and exclusions.
- P2bs adds fixed time offsets to `timeline.compute`. A separate schedule retains original window numbers, exclusions and clipping on a complete source in TAI nanoseconds. The Rust API, read-only MCP, knowledge pack and Skill share source identity.
- P2br Web now shows A only, B only and XOR on a shared axis with links to the original changes. Responses must match the requested order and source digest.
- P2bq Native comparison displays A only, B only and XOR on the same time axis. Each selection binds the source set, endpoints and solve hashes. Windows link to the original changes.
- P2bp The Rust library, `timeline.compute` and read-only MCP provide both differences and XOR on two full sources. Each interval links to its original changes. Filters and groups leave the computation intact.
- P2bo Web timeline layers support gap groups, dashed connectors and jumps across pages. Check indexes against the original job, sources and complete lanes before replacing a result.
- P2bn Native timeline layers show grouped intervals with dashed connectors and separate selected and gap totals. Click a group number to seek its first member. Interval numbers still identify the original solve.
- P2bm `timeline.compute` and read-only MCP support per-lane gap grouping with original ordinals, individual gaps and separate time totals. Knowledge pack 102 exposes the rules and verification scope.
- P2bl The Rust library groups each lane by gap threshold and retains original ordinals, selected durations and bridged gaps. The offline Lean command checks the groups. Exact formula search exposes the grouping theorem and its limits.
- P2bk Web timeline layers now support the first or last N intervals. The client checks duration, ordinals, sources and digests against the request and complete lanes. A separate action requests a backend index.
- P2bj Native timeline lanes support first and last N selections. Marking, seeking and details keep original ordinals. Narrow tables stack the two timestamps so the stop remains visible.
- P2bi `timeline.compute`, the Rust library and read-only MCP support the first or last N intervals per lane. Inclusive TAI duration bounds apply first. Original ordinals, chronology and the full partition are preserved. The knowledge pack and Skill describe the evidence scope.
- P2bh Web timeline layers now share Rust duration selection with the desktop. Fixed clips drawn for zero matches, confusion between original ordinals and page offsets, and stale evidence after same-page cursor changes.
- P2bg adds an SVG duration filter to the native layered timeline. Rendering, picking, boundary navigation, marking and snapping use the same Rust selection rules. Pages and details retain original ordinals. Localized the controls in eight languages.
- P2bf adds duration filtering to `timeline.compute`, the Rust library and read-only MCP. Each lane reports original row numbers, the count and the total duration selected. The web client checks the index against the request.
- P2be checks coverage and gap partitions in Rust for both reports and archive replay. `cargo xtask lean --partition` verifies the hit count at every integer tick for a pinned result. Read-only MCP and knowledge queries expose the theorem and source hashes.
- P2bd adds a fixed-width arithmetic model for a single `access.interval.accumulate` call. Rust and read-only MCP expose the same evidence and outstanding obligations by formula digest.
- P2bc adds a reusable Rust timeline duration check and local Lean instance proofs. Exact `knowledge.search` on `access.interval.accumulate` describes the separate finite-set lemma, checks and open obligations.
- P2bb publishes completion only after encoding the whole task response. A retained HTTP 413 requires resynchronization on both new and resumed subscriptions.
- P2ba checks the original request bytes, retained ticket and progress before resuming a remote analysis. A rejected recomputation leaves the last checked timeline and download intact.
- P2az keeps queued MCP results under the original task handle. Another submission cannot publish a result, prevent cancellation or skip a later check for stale inputs.
- P2ay shows combined window sources and interior changes on desktop and Web. The Web client rejects a full intersection substituted for a distinct-object result. Rust and read-only MCP can return grouped changes with directed identities. Knowledge pack 93 includes the option.
- P2ax adds a clock button and B shortcut to inspect TAI brackets, analysis clips, conditional durations and the solve digest on the native timeline. Native and Web now share filter and event checks. This prevents swapping the results of two filters on the same site.
- P2aw lets users inspect search brackets, analysis limits, conditional duration bounds and the solve digest on a selected Web source window. Rust checks TAI nanoseconds and formula evidence for each event.
- P2av adds filter icons with hover and keyboard descriptions to the Web timeline. The shared ruler now includes read-only union, intersection, gap and optional distinct-object rows. Selecting a clip follows its page and TAI position.
- P2au fixes the Web viewer rejecting valid four-track results when canonical source order differs from display order. Check directed endpoints, filters and solve digests per track. Validate scenario times, events, tick totals, gaps, longest windows and coincidence metadata before display or download.
- P2at uses integer TAI nanoseconds for track, union, intersection, gap and distinct-object durations. Fixed valid reports being discarded on desktop and the first duration row being clipped in a four-track view. Knowledge pack 92 links `access.interval.accumulate` to its mathlib4 theorem.
- P2as prevents repeated evaluations at indivisible TAI steps and rejects altered event evidence and out-of-range timestamps before timeline serialization. Access, AER and timeline tracks share tick bounds, conditional event radii and duration ranges. Added mathlib4 theorems for `access.event.bracket` and `access.window.duration`.
- P2ar unifies ellipsoid visibility, conic aperture and local elevation in the access solver and formula library. It fixes surface chords, tangency and narrow cone classification. Access, timeline and AER distinguish actual probe and report geometry. Window times are checked against event brackets.
- P2aq validates site and target epochs and coordinates and rejects failed satellite inverses. Basic and kinematic subpoints expose longitude validity. LLA reports and read-only MCP preserve projection paths, formula IDs, input digests and proof limits.
- P2ap registers inverse geodesy and four frame functions. Reject the more distant equatorial stationary point when two nearest points exist. Use the registered Rust forward formula for sites. Refresh Scenario and Satellite skills and remove the public formula exception list.
- P2ao adds replayable interval proofs for signed elliptic Kepler outputs and registers window selection, cubic Hermite and four time conversions. Correct TLE day rounding, inverse Gregorian dates, nonfinite time results and selection on rounded distance ties.
- P2an uses Lean to check one two-body Kepler output at the epoch of Vallado case 00005. Rust matches exact eccentricity, mean and eccentric anomaly bits and the requested tolerance. MCP and the skill identify individual output evidence separately.
- P2am unifies elliptic state conversion for classical elements, TLE TwoBody, the positions of secular J2/J4 and the initial state of HPOP. The new solve preserves signed small phases, bounds iteration and rejects exhaustion. Thirty scoped theorems now include Kepler existence, uniqueness and a conditional error bound. State sources identify the applicable kernel scope and formula digests.
- P2al links the 27 registered formulas to scoped Lean 4.7.0 proofs against pinned mathlib4. Rust checks declaration bindings, proof inputs and explicit gaps. Knowledge search and read-only MCP expose sources, statements and unresolved obligations. Removed inferred test tolerances, corrected stale orbital entry points and restored the J3 equatorial gradient in the standalone force routine.
- Expose `MissionSnapshot::lla_state` and `lla_track` in Rust, `kinematics:true` in `object.subpoint` and `kind:lla` in report preview and generation. WGS84 position and rates, Earth-fixed velocity heading, geocentric coordinates of the normal foot and its speed share one state. Five SVG controls select three timeline lanes. Fix the inverse height near the rotation axis.
- Frequent actions now use themed SVG buttons across the toolbar, tree, editors, analysis, reports, data panels, welcome screen and layered timeline. Desktop controls offer hover and keyboard hints. The browser timeline shares the artwork. Electric Orbit colours preserve visible time scales, frames, units, model limitations and confirmations.
- Align workspace panels, layered timeline controls and property fields. Separate crowded labels without moving points. Correct the OEM label. Scope twelve object skills to actual operations with optional registered inputs. P2ai adds a project choice of IERS 2010 CIO rotation for fixed states, rendering, timelines, MCP, reports and skills.

- P2ah adds Earth-fixed attitude and same-epoch orientation differences to `eop.at` for Rust, MCP and HTTPS. Added a Rust interface for pinned external IERS X, Y and s coefficients, registered `frames.cio.iers2010` and refreshed the Skill and knowledge pack. Separated native and synchronous WASM job dispatch and scoped native staging handles to close before replacement or cleanup.

- P2ag adds read-only WSS task notifications over mutual TLS for native Rust and the layered WASM timeline. Resume by ticket and sequence, verify scenario revision and data snapshot, then fetch final results over HTTPS. Updated the MCP guide, Skill and knowledge pack.

- P2af adds the async `stkcraft-compute-web` Rust/WASM library and a same-origin layered timeline sharing native protocol checks. Includes local track ordering, solo, visibility, compact layout, playback, seek, distinct-object thresholds, cancel, reconnect, export, MCP workflow and knowledge updates.

- P2ae adds the headless `stkcraft-server` and independent Rust library `stkcraft-compute-https`. Single-project read-only sessions support mutual TLS, discovery, source checks, reconnection, cancellation and repeated terminal reads. Updated MCP source projection, Skill and knowledge pack.

- P2ad adds L3 `stkcraft-compute-api` and Rust `LocalClient` with discovery, revision checks, nonblocking tasks, cancellation and single publication. CLI, MCP and direct engine calls share a single analysis slot. Updated the Skill. CLI info, script and report output now propagates closed-pipe errors.

- P2ac moves NAIF catalog selection and transactional loading to the Rust ephemeris library and engine. Native UI, CLI and MCP share verification and publication. Updated source summaries, state preconditions, Skill and knowledge pack.

- Added a Concurrent lane to the layered timeline. Rust, CSV, MCP and the Skill count distinct counterparts of a shared endpoint, combining multiple filter tracks for each object.
- Native MCP supports optional 2025-11-25 tasks for tracks, access, timeline computation and report previews. Poll, cancel and retrieve results repeatedly. Control-channel track computation runs outside the session lock.
- Rust snapshots and read-only MCP sample Cartesian positions and velocities over an analysis period or a timeline window. Return exact TAI instants and per-point OEM evidence. Update the operator Skill and command catalog.
- Set analysis bounds in the scenario editor and `scenario.set`. Prefill from timeline marks with cancellation, stale draft checks and leap-aware duration previews. Edit replies now reflect committed undo and redo availability.
- Access, AER and timeline layers share signed range rate. Separate approach, recession and bounded intervals. Display limits and subsecond durations. Expose sampling settings and whole-view edits in writable MCP and update workflow and Access skills.
- Add two geocentric nadir modes for center-mounted Earth satellite sensors. The inspector, timeline layers, 3D, Rust and MCP share the same axes and expose the velocity frame and TAI time scale.
- Preserve fixed azimuth at nadir, align rectangular apertures with access and remove silent angle clipping in 3D. Active timeline clips retain lane colors and show durations where space permits. Add `sensor.pointing`, a rectangular aperture formula, an MCP tool and updated object skills.
- Bind zero-offset OEM satellite sensors to the position and velocity of their mount. Preserve sensor identity in states, tracks, reports and timeline layers. Use the WGS84 normal for the Earth nadir direction in 3D.
- Recover near-peak passes with fixed-site elevation rate reversals, distinguish repeated endpoint pairs on the timeline and keep an interior geometry and rate sample on short passes. Update the MCP workflow Skill.
- P2s shares instantaneous Earth orientation between the Rust scenario, MCP `eop.at`, timeline views and control replies. It tracks polar motion and UT1 predictions separately. CLI project rendering and scene PNGs carry a `STKCraft.EOP` record. Missing required current states prevent export.
- Add per-pass AER elevation and slant range extrema, event times and time-weighted means to four timeline lanes, TXT, CSV, read-only MCP and Skill. Generate knowledge pack 61.
- Added ground observer azimuth, elevation and range rates from simultaneous ECEF relative states, sharing access digests and time grids. Linked timeline lanes and tables support exact seeks and scrolling. Updated CSV, TXT, PNG, SVG, read-only MCP, skill and knowledge pack 60.
- Determine daily EOP dependencies by frame transformation. States, tracking, access tracks and reports distinguish loaded and used tables and check velocity support extended by 0.5 s on each side. Update read-only MCP and the skill. Fix previews independent of the table and negative zero for empty tracks.
- Extracted the embeddable [Rust MCP library](../../crates/mcp/src/lib.rs), added a [workflow Skill](../../.agents/skills/stkcraft/SKILL.md) and exposed 12 generated object resources. Added `eop.at`, `object.state` and pinned `--eop-file` startup with `--project`.
- Added a read-only IERS coverage lane, digest-pinned local daily files, `eop.load` and `eop.at`. Fixed fixed-width column selection and leap-second interpolation.
- The [timeline](../../crates/ui-egui/src/timeline/tracks.rs) supports solo from each access track header or S. Focus follows track selection and ordering. End solo restores the prior eye states. Show all tracks makes all sources visible.
- Output checks protect the mounted library. Search and citations retain physical PDF pages. HTTP sends only the approved question by default. Users can select redistributable excerpts per request by digest. See [library](standards-library.md) and [send scope](ai.md).
- MCP accepts `--project` at startup. `--read-only` filters discovery and execution by command effect. Added `scenario.info`, `timeline.list`, `timeline.compute` and path-free `report.preview`. GUI and CLI in-memory reports use the same preview command.
- Added [track transport](../../crates/ui-egui/src/timeline/transport.rs). Up/down navigate the current track. Shift+up/down navigate visible sources and select their objects. Left/right step in TAI seconds. J/K/L reverse, pause and play forward. Step and rate are adjustable. Fixed grouped labels collapsing at canvas edges and duplicate names sharing one label position.
- Added [shared playback marks](../../crates/ui-egui/src/timeline/range.rs). I and O set endpoints. X marks the current interval on the selected lane. Shift-drag, snap to visible edges, resize, zoom and loop. Click a marked time or use Shift+I/O to seek.
- Access reports and [chart lanes](../../crates/report/src/access.rs) share unrounded windows. Show access and gaps across the full analysis span. Click [start or stop](../../crates/ui-egui/src/timeline/report.rs) to seek by original time. Linked exports recompute on a worker and check the context and every endpoint. Fixed the legacy Rust chart extent and PNG grid obscuring data.
- Select ICRF on the timeline to switch between [position and velocity tracks](../../crates/ui-egui/src/timeline/profiles.rs). Three components share time with station tracks. Tables, curves and charts consume the [same unrounded samples](../../crates/report/src/orbit.rs). Switching retains samples and the playhead. Click to seek by original time. The UI identifies geocentric ICRF, units and cadence.
- Add three [local azimuth, elevation and slant range tracks](../../crates/ui-egui/src/timeline/aer.rs). Select a source row and choose AER to inspect aligned points, focus a pass and seek from the table or a curve. Check access settings and reporting cadence separately. Discard previews on source changes.

- Add [combined tracks](../../crates/ui-egui/src/timeline/intervals.rs) below the pinned rows for any, all and gaps over the full analysis range. Share the playhead, select intervals, seek to either boundary, inspect the longest span and copy all three sets as CSV. Prevent unpinning an input from a combined row.
- [Object selection](../../crates/ui-egui/src/selection.rs) links the tree, legend, properties, 2D map, 3D picking and timeline. Dock side panels on wide screens. Switch tracks with Alt+↑/↓ and select either endpoint. Ambiguous matches require an explicit choice to prevent linking an unrelated report.
- Add [named views](../../crates/ui-egui/src/timeline/views.rs) with save, update, delete and whole-view replay. The command palette opens the editor. Commands and projects reject positional arrays for named objects. Four `timeline.*` commands share scenario validation and access computation. Store filters, order, visibility and swatches by object ID along with the selected row, height and relative viewport.
- Dock a [multitrack timeline](../../crates/ui-egui/src/timeline.rs) below the main view with a common ruler, playhead and zoom. Compute per station, pin results, drag to reorder, toggle visibility and seek to original interval boundaries. Selection drives the table, map, 3D view and linked reports. Fix the map stretching windows over the whole scenario.
- Run native access, report and chart panel jobs and local control requests through the same [background analysis](../../crates/engine/src/analysis.rs). Show actual state calls, support cancellation, expire obsolete previews and check session, scenario, sources and output changes before publication. Compare scenario contents before publication to catch in-place Rust edits. Protect loaded kernels and bound PCKs from project saves, reports, charts and screenshot writes. Window captures reject oversized images and report save failures with a nonzero exit code.
- Unify KVN and XML subset imports under the [CCSDS OEM evaluation rules](coordinate-systems.md#ccsds-oem-evaluation). Preserve exact samples, explicit fallback choices and window evidence. Check continuous domains and tracking targets. Split 2D and 3D paths at segment changes. Isolate source verification by identity and policy. Protect referenced inputs from project, report, chart and scene PNG writes.
- Search access events adaptively by default. Access, recomputed reports and charts share one solve per request and return matching brackets, failed conditions and evaluation counts. Preserve short observed gaps. Check isolated hits for tangency and handle decimal grid endpoints on the TAI timeline.
- Restore the J2 term in near-Earth SGP4 drag coefficient C2. Invalidate samples on undo, redo and changes to published GM verification. Access checks a sensor through its own resolver, including the refusal for unsupported OEM mounts.
- Bind mission states to object, source, scenario, external data generation, exact TAI epoch, frame and origin across access, orbit reports, maps and 3D views. Preserve SGP4, two-body and HPOP velocities. Label supplied access windows as unverified.
- Align default analysis bounds for playback, load, read-only import, access, reports, charts and the CLI. Use signed TAI minutes from epoch and preserve sub-minute playback spans. View, edit and undo scenario sampling and tolerance together in the panel.
- Apply site masks and sensor apertures at both endpoints. Correct grazing WGS84 occultation and zenith tracking for rectangular apertures. Add targets, paging, midpoint navigation and report handoff. Block stale displays and exports after changes to the scene, source availability, pair or constraints. Wait for queued kernels on startup.
- Add function-level DEBUG records, labels in eight languages and the [mission analysis design and acceptance criteria](mission-analysis-design.md).
- Follow the [foundation plan](superpowers/plans/2026-12-21-mission-foundations.md) to validate sensor links consistently at creation, edit and load. Resolve access endpoints without recursion. Check the dynamical owner of resolved states in access and orbit reports.
- Compute cone angles using the cross and dot products of normalized directions to reduce inverse-cosine rounding errors at small angles. Check on-axis, inside, outside and opposite directions with synthetic vectors.
- Persist project-local IDs for satellites, facilities, targets and sensors. Validate sensor edges by ID. Keep command visibility and allocation history through undo and redo. A failed edit or open preserves the active scene, time and history.
- Resolve frame 1 as ICRF for DE440s, SAT441, JUP365 and MAR099 with verified catalog digests. Report `frame1Axes` in SPK source metadata. Separate external data tests from offline checks and reject missing sources. Reject non-finite position or velocity after interpolation, rotation or path composition.

### Migration

- P2dt · Project format unchanged. Recompute access, AER, LLA and timeline pins. Reject replay when required local angle metadata is missing or inconsistent. Last-place rounding can change for ordinary inputs too.
- P2ds · Keep the matrix API. Preserve REF_FRAME_EPOCH across KVN and XML. Reject attributed XML metadata scalars and unsupported frame epochs in exact replay. Use the original bytes for pins.
- P2dr · Read complete legacy files with aliases such as VX. Writers use canonical names such as X_DOT. Partial matrices now fail. Revisit original messages when an older export already filled missing fields with zeros.
- P2dq · Keep formula IDs and the project format. Refresh the bundle and host records. Both covariance and Kepler digests now include the shared decoder.
- P2dp · The formula ID and project format stay stable. Review the theorem, commit and bundle digest together. Refresh host bindings before use. Old evidence does not match the new host.
- P2do · Existing `open` and the project format are unchanged. The new entry requires a local absolute directory. Fail the entire request on catalog, file or digest mismatch. No fallback.
- P2dn · The service exposes the same commands and inputs. Read `error.data.class` when present. Older responses and protocol errors can omit it.
- P2dm · Keep the existing export. For a review record, pass five raw logs, two Cargo archives and the scoped proof bundle to `cargo xtask assembly --verify <directory>`.

- P2dl · Project files are unchanged. Ordinary drag exposes its unverified legacy profile. Recompute prior analyses because drag source hashes now bind both the profile and the frame model at every gravity degree.

- P2dk · `version remote-check` reads the manifest and both histories from one Git tree. Preserve the full mainline records and document corrections in a new version. Project format, algorithms and provider versions are unchanged.

- P2dj · Assembly v1 adds read-only `referenceVersion` for space safety. Its service `version` stays null. No new dependencies or data transfers.

- P2di · Project formats are unchanged. With `srp` or `thirdBody`, the host must load pinned DE440s and activate naif0012.tls before mission queries. No automatic downloads. Sun and Moon catalog GM values now use TT-scaled DE440 values from gm_de440.tpc. Recompute affected trajectories, reports and replays. Drag needs orientation support over the integration interval plus half a second at either end.

- P2dh · No project format or degree 0 or 2 gravity change. Propagate degree 4 and 8 again, including implicit HPOP defaults. Regenerate derived reports and replay digests. A bound daily file must cover propagation. Missing samples fail closed.

- Select a track to locate its endpoint. Select an object again to cycle through related lanes. The top right controls toggle the inspector and dock height. No project or export migration.
- Windows start closed. Open them from the toolbar and drag the title bars. Esc restores the previous layout from scene focus. Positions last for the session. No project conversion is required.
- P2cd Preserve SpiceTimeModel, the mission epoch, UTC policy, numeric limits and OutOfRange errors. No file migration.

- P2ci Preserve the project format. State sources gain `surfaceReference`. Recheck reports, timelines and caches against the updated formula evidence and knowledge pack.
- P2ch Preserve the project format, formula IDs and evidence digests. Bundle checks require an independent SHA-256 and leave the host registry intact.
- P2cg Keep the project format. Field queries share stored or inverse coordinates with subpoints. Exact echo is the default. Only explicitly authorized magnetic inputs may accept an adjacent binary64 echo. Retain both requested and evaluated inputs. Require sourced historical coordinates for spectra.
- P2cf Keep the project format. Ordinary `drag:true` retains exponential density and zero EOP with no service calls. Recompute trajectories and derived analyses that use drag or RKF45.
- P2ce Keep handle verification, block reads, axes and velocity scales. Support covered type 13 singleton tangents. SPK odd-width ties use the later node and exact even-width nodes close the bracket. Recompute prior results. OEM, project format and the legacy centre convention remain unchanged.
- P2cc Keep both public central body types, stable catalog codes, display order and project serialization. No physical data or schema changes.
- P2cb Discovery now reports `externalService` and requires authorization. Existing OPM files still load. Never infer completeness from zero-filled values.
- P2ca Project format unchanged. DUT1 may differ in low bits. Preserve the original build and bulletin for bitwise replay of historical results.
- P2bz Persisted epochs and project formats are unchanged. Use `cargo test --manifest-path crates/time/Cargo.toml` for the local adapter sharing the upstream name. Zero vectors have no direction. GeoCalc uses zero longitude at a pole.
- P2by Use middle drag for the former desktop right-drag translation. Right drag down approaches and up recedes. Home restores the view. Removed Web-only distance limits. Project formats, capabilities and mission time are unchanged.
- P2bx Enable both `includeTransitions` and `includeGapExtrema` in `timeline.compute` to receive `intervalReport.gapExtrema`. Existing requests omit the index by default.
- P2bw Enable both `includeTransitions` and `includeIntervalExtrema` in `timeline.compute` for `intervalReport.intervalExtrema`. Rust and MCP support replay. Existing requests and projects retain their formats.
- P2bv Rust callers can use `checked_schedule`, `selected_schedule` and `Transitions::schedule`. Existing JSON APIs, MCP parameters and project files remain compatible.
- P2bu Use `T` on a timeline with transitions. Enter previews the offset locally. Request a new index from the inspector. Download retains the last verified server response. Existing projects need no migration.
- P2bt Press `T` with pinned access results. `Alt+T` changes the source and Enter applies the offset in ns. `Alt+J/K` browse rows, `Alt+I/O` return to original bounds and `Shift+T` seeks a retained start. No project migration is required.
- P2bs first obtain the view’s source-set digest. Request a schedule with `includeTransitions: true`, `offsetSource`, `timeOffsetNs` and `expectedSourceSetSha256`. Positive shifts are later and negative shifts earlier. Omitting the operation preserves the original output. No project migration is required.
- P2br Press D to toggle, Alt+A or Alt+B to cycle, Shift+D to swap and B for active window evidence. Only explicit index requests send the pair. Downloads retain accepted bytes. No project migration.
- P2bq With at least two pins press D, Alt+A or Alt+B to cycle, Shift+D to swap and B for active window sources. The session selection leaves project files and combined CSV unchanged.
- P2bp Obtain the canonical sources and their digest before passing `leftSource`, `rightSource`, `expectedSourceSetSha256` and `includeTransitions: true`. Existing requests and project formats remain unchanged.
- P2bo Use the desktop shortcuts and TAI seconds. Local edits leave downloads intact. Use the compute button beside download for an indexed result. Existing projects and ungrouped requests need no migration.
- P2bn Press F and use Alt+PageUp or Alt+PageDown in an input to keep longer or shorter gaps. Enter seconds. Blank disables grouping and zero is valid. This local filter leaves projects, CSV and command responses unchanged.
- P2bm Choose either `keepGapsAtLeastNs` or `keepGapsAtMostNs`. Omitting both preserves the response. To check grouped archives, supply the original direction and threshold to `cargo xtask lean --groups`. The project format is unchanged.
- P2bl Enable `access-evidence` for `GapRule::group`. `cargo xtask lean --groups` reads existing full responses. The project format, MCP parameters and timeline views are unchanged.
- P2bk Press `F` and use `Alt+Home` or `Alt+End` in an input to choose an end. `Enter` applies locally. Downloads changed from `timeline.json` to `timeline-<SHA-256>.json`. Update scripts expecting the old name. The JSON and project formats are unchanged.
- P2bj Press `F`, choose `Alt+Home` or `Alt+End` in a field, enter N and press `Enter`. Leave N blank for all duration matches. `Shift+F` clears both criteria. Projects, CSV and MCP require no migration.
- P2bi Supply either `firstIntervals` or `lastIntervals` as an integer from 1 to 20,001. Omitting both preserves the original reply. Projects require no migration. Indexed archive replay requires `includeTransitions` and a separately retained digest.
- P2bh Use F to edit inclusive bounds in seconds, Enter to apply, Esc to discard edits and Shift+F to clear. Local filters preserve the complete JSON download and SHA-256. Projects, Rust commands and MCP parameters require no migration.
- P2bg uses F to open, TAI seconds for entry, Enter to apply and Shift+F to reset. The Rust command and MCP still take nanosecond strings. This session view requires no changes to project files or full CSV output.
- P2bf keeps the old response when both `minimumDurationNs` and `maximumDurationNs` are omitted. Specify either or both as inclusive decimal strings in TAI nanoseconds. `intervalReport.durationSelection` indexes existing rows. No project migration is needed.
- P2be keeps timeline results, formula digests and `--timeline` duration certificates compatible. `timelineAudit.partition` adds guidance for `access.interval.accumulate`. No project migration is required.
- P2bd preserves the existing formula and timeline result digests. `knowledge.search` adds `formula.evidence.fixedWidthModel` for this formula. Other Rust projects can call `stkcraft_mathlib::interval_machine::checked_for`. No project migration is needed.
- P2bc preserves project and result bytes. Use the `access-evidence` feature, compact results with `includeTransitions: true` and independently retained SHA-256 values. `cargo xtask lean --timeline <file> <sha256>` runs offline. Local certificates stay outside the registry.
- P2bb keeps the 32 MiB response cap and wire format. On `response_limit`, stop polling and keep the last checked result. A narrower query requires a separate user decision.
- P2ba recovery requires a server with the read-only `/verify` route. Keep the original Rust `Recovery` in memory. Never resubmit automatically. Browsers now request transitions when advertised, which can change the exported JSON and digest.
- P2az clients must poll, retrieve or cancel an outstanding task before submitting another. A competing submission returns `-32001` even after the worker finishes. Project and result formats are unchanged.
- P2ay keeps project files and the default `timeline.compute` response unchanged. Use `includeTransitions: true` with an updated backend for `intervalReport.transitions`. The extended response has a different byte digest. Solve and query digests remain valid.
- P2ax preserves project and wire formats. Rust callers can read checked edges through `intervals::Evidence::events()`. Rebuild both clients and recompute results with missing evidence.
- P2aw keeps project and wire formats unchanged. Rebuild the Web client. Rust consumers can enable the optional `access-evidence` feature of `stkcraft-compute-api`.
- P2av preserves project files, APIs and compact JSON. Rebuild the Web client. Display order and visibility do not modify result membership.
- P2au requires no project changes. Update both ends and recompute old timeline replies that lack v2 evidence. Set `STKCRAFT_P2AT_DIR` for archived P2at tests.
- P2at requires no project conversion. Recompute old report digests. Update Rust `Series` and `Table` literals for the new fields. Read timeline CSV by column name to accommodate appended nanoseconds and proof metadata. Distinct endpoints collapsing onto one tick now fail.
- P2as uses knowledge version 91. The project format and numeric columns are unchanged. Recompute both fixed and adaptive access digests to include events. Refresh reports that depend on the changed proof inputs. Parse nanosecond differences in `tai` and `duration` as decimal integer strings.
- Knowledge version 89 keeps the project format unchanged. Add `geometry` to `AccessSolution` literals. Visibility retains the 1 mm scaled-radius allowance. Refresh access, timeline and LLA digests after the proof input changes. CSV and TXT carry evidence in comments.
- Knowledge version 88 keeps the project format unchanged. Preview again before exporting because LLA context hashes now include projection evidence. CSV and TXT add comments with unchanged data columns. Check `longitudeDefined` for basic polar longitudes.
- Knowledge pack 86 → 87. Project files and MCP request schemas are unchanged. Nonregular inverse normals return `None`. The legacy vector API returns a nonfinite vector for invalid latitude. Rust consumers can call `formulas::frames::geodetic_to_ecef` for an `Option`.
- Knowledge pack 84 → 86. Older evidence defaults to empty `additionalOutputs`. Rust struct literals need `ScopedProof.additional_outputs`. Project files are unchanged. Exact decimal TLE ticks move case 00005 forward by 1 ns. An edited `epoch_day` takes precedence. Dates before 1582 use the proleptic Gregorian calendar. Invalid dates and overflowing offsets return `None`.
- No scenario migration. Rust struct literals for ScopedProof must set the new optional certified_output field. Knowledge version 84 updates the proof digests and certifiedOutputs count. Refresh affected state pins.
- No project migration. The optional ellipticKernel field changes state-context pins on affected paths. Refresh previews before reusing a pin. Previously unresolved elliptic inputs may return errors. SGP4, SDP4 and OEM evaluation retain their own paths.
- P2al adds optional evidence to knowledge formula records and exact-ID search responses. Existing JSON without evidence stays readable. Rust code constructing FormulaInfo literals must supply evidence or use the constructor. Rebuild proof evidence and the knowledge pack after input changes. Existing scenarios and command parameters are unchanged.
- The project format is unchanged. Existing single-point fields remain available. Invalid satellite inversions fail. LLA reports use TAI, degrees, kilometres and seconds. Undefined angles are null in JSON and blank on export. Changing rotation model or sample grid invalidates `expectedContextSha256`.
- Deploy `assets/icons/*.svg` with their notices. Controls no longer depend on the 29 PNG derivatives. Missing desktop button artwork falls back to short text. Projects, commands, MCP and export formats are unchanged.
- Legacy P03 projects and timeline archives keep their model. CIO projects require the pinned daily table and three verified series. Recompute after replacing the policy. The catalog drops unsupported fields and operations. Use `includeSchemas` and check transport permissions.

- P2ah preserves project files and existing responses when `rotation` is omitted. Comparison requires three numerical tables selected by the host. See the [MCP guide](mcp.md#inspecting-earth-fixed-attitude) for hashes and usage. No new dependencies.

- P2ag preserves the v1 JSON and MCP task interfaces. An optional response header advertises events. Older services retain HTTPS polling. No project migration is required.

- P2af keeps the project format and default native deployment. Enable `--web-dir` explicitly using the [runtime guide](runtime-and-data-services.md#same-origin-layered-timeline).

- P2ae keeps the project format unchanged. Start the server explicitly. MCP omits GM paths, local diagnostic text and OEM filenames. Check originals using source hashes.

- Project format unchanged. `stkcraft-cli info --compute` emits local capabilities. A synchronous analysis now returns `analysis_busy` while another analysis awaits publication. Keep the current handle to retrieve the result or request cancellation.

- Project format unchanged. Native CLI accepts paired `--kernels` and `--kernel-focus` options. MCP clients should use hashes because `kernel.list` and `kernel.state` now omit source paths. Detailed native engine replies remain available.

- `timeline.compute` accepts paired `anchorId` and `minimumObjects`. Name-only requests retain the previous report. Knowledge pack 69. Project format unchanged.
- Existing protocols and WASM retain synchronous calls. Native clients negotiate the capability and check each tool’s task support. Updated the workflow Skill. Project format and tool counts are unchanged.
- Existing `propagate.track` calls retain `minutes`, `step` and display units. Select the new km and km/s output with `sampleSeconds`. Knowledge pack 68 leaves project files unchanged.
- Project format remains 14. `scenario.info` adds UTC and signed minute bounds. Explicit period edits seek to the start. Epoch fractions over nine digits and non-string names now fail. The Rust UI draft adds bounds, duration mode and revision. Knowledge pack 67. MCP exposes 28 tools in writable sessions and 17 in read-only sessions.
- Project format remains 14. Older builds reject views with the new filter fields. Rust callers must handle `AccessConstraint::RangeRateKmS` and supply the two optional `TrackFilters` fields or use `..Default::default()`. Knowledge pack 66 contains 68 commands and 25 formulas. MCP exposes 17 read-only tools and 27 tools in writable sessions.
- Project format stays at 14. Earlier builds reject files using `nadirEci` or `nadirEcf`. Object queries omit fixed angles for those modes. Rust callers must handle the new `Boresight` variants. The UI's `PendingEdit::Sensor` now uses `PointingMode`. Recompute access digests involving sensors or explicit rectangular limits. Knowledge pack 65 contains 68 commands and 24 formulas. MCP offers 17 read-only tools and 24 in a writable session.
- Project format stays at 14. `propagate.track` adds `stateContext` and rejects steps that cannot advance TAI. Read-only MCP adds track queries. Writable sessions also allow sensor creation and pointing changes. Knowledge pack 63 updates object skills.
- Refresh adaptive v1 digests. The fixed grid keeps `access-v1`. Rust `AccessSolution` literals need `elevation_subdivisions`. Allow a midpoint when a window has no interior sample. Project storage is unchanged.
- Use `render --project … --out …` with a new destination. Pass `--eop-file` for pinned projects. Omitting the project keeps the sample. The project format is unchanged. Use builders for Rust `Scene` and `WorldSnapshot`, which gained fields. Each 2D PNG dimension is limited to 8192 pixels.
- Existing projects and sampled reports are unchanged. Use `kind=aer` and `series=summary` in `report.preview` or `report.generate` and read `summaries`. Rust callers use `stkcraft_report::aer::summarize`.
- Project format and default AER fields are unchanged. Use `kind=aer` and `series=rates` with `report.preview`, `report.generate` or `report.chart`. Recession is positive. Both angular rates are absent at the vertical. Rust callers use `Table::rate_rows()`.
- Project format unchanged. Refresh context digests before sending `expectedContextSha256` for projects with daily policies. Read prediction flags, `supportStartTai` and `supportStopTai` only when `stateContext.dailyEop.used` is true. CSV and TXT daily comments carry usage and applicable TAI bounds.
- The project format and stdio entry point remain compatible. Read-only sessions expose 15 tools and full sessions 20. Protocol DEBUG names move to `mcp::` while the CLI records startup. Lines over 16 MiB end the session.
- Existing unset and constant projects still open. The optional schema 14 `finals2000a` extension requires this reader. Rebind the external file on reopen. Prediction use requires opt-in.
- Solo is local to the current display. Saved views keep each track’s ordinary visibility and require no conversion.
- `standards.get` checks supplied path and digest together and rejects non-PDF or out-of-range pages. Rust `Document::citation` now returns `Option<Citation>`. Existing question consent excludes library data. HTTP excerpts need separate permissions. No project migration.
- No project migration. Regenerating the command and documentation indexes advances the knowledge pack from 52 to 55 with 65 commands. Control retains `error.code` and adds `class` for engine errors. Modern MCP separates invalid arguments from tool execution failures. Legacy codes are preserved. Five write-capable tools remain available without `--read-only`. See [MCP](mcp.md).
- The session defaults to a one-second step and retains the previous 60× rate. Neither changes solver settings, project format or dependencies. Active loops bound discrete steps. Unrepresentable exact destinations are rejected.
- Marks are session only. Closing the timeline stops range looping. Replacing the scene or successfully recomputing a named view clears the range. The analysis span and reports stay unchanged.
- Access reports add `samples`, `intervalSummary` and CSV comments. Access charts require at least 320×200 and a nonempty table. Supplied lists alone are unverified. Combining them with solve inputs requires `expectedContextSha256`. CLI accepts search settings, constraints and a digest. Object inventories export TXT/CSV only and reject unsupported charts. No project format or dependency change.
- Orbit reports and charts still default to ten equal intervals. Set `sampleSeconds` or `--sample-seconds` for up to 10,000 rows including the exact stop. Reports add `samples`. Allow variable decimal precision and skip `#` metadata. Orbit charts require at least 320×200. Use `series` or `--series` to choose `position` (default) or `velocity`. Orbit chart provenance restrictions on external GM bindings remain. No project format or dependency change.
- `report.generate` and `report.chart` accept `kind: "aer"`, `sampleSeconds` and `expectedContextSha256`. Reports include `samples`. Skip `#` metadata lines before the CSV header. No project format change. Reports reuse workspace `mathlib` and `serde`. With `serde_json` `float_roundtrip`, some existing decimals may parse one floating-point interval away from the old reader.

- Pin completed results and choose Combine tracks. Hidden pins count, unpinned results are excluded. Derived data lasts for the session. No project migration. Access results gain `stateContext.access.contextSha256`. `timeline.compute` adds `intervalReport` and keeps individual tracks. Strict response readers need to accept the new fields.
- Open View → Timeline. Save up to 16 views with eight pinned rows and 20,000 intervals per view. Results last for one session. Save the project after editing views. Schema 14 gains optional `timelineViews`. Older strict readers reject projects containing it. The scenario crate reuses workspace `schemars`. Rust scene revisions now compare TAI epoch, analysis limits and sampling settings as well. Double-click a mission tree row to open properties. Rust struct literals need `TreeRow.object_id` and `Scene.map_anchors`. Selection requires no project migration.
- One background analysis per engine. Competing submissions may receive `analysis_busy`. Keep the TCP write side open until the reply and inspect the destination before retrying. Background exports require same-directory staging and hard links for new files or replacement of existing files. See the [local protocol](control-protocol.md).
- Schema 14 retains the optional `missingInterpolation` choice. Older strict readers reject that field. The 16-source cap counts distinct identities. Missing declarations default to exact samples. Recheck legacy inputs with missing OBJECT_ID, partial declarations, even Hermite degree, covariance or extra metadata. Exact nodes report a single-point window. The scenario crate reuses `sha2`.
- The project still stores step and tolerance. Use `searchMode: "fixed"` for fixed discovery. Both modes now limit the entire search to one million evaluations and 10,000 windows. Recompute prior results. External windows cannot specify a search mode. See the [protocol](control-protocol.md).
- Recompute TLE-based SGP4 states, tracks, reports and access windows. A changed trajectory can move a boundary by more than the event refinement tolerance. No file schema or dependency change.
- Schema 14 is unchanged. Rust resolvers return `ObjectState.identity`. Pass the original scenario to `resolve_for_body` and `map_object_position`. See `stateContext` in the [protocol](control-protocol.md). Non-Earth fixed results use `origin=parent`. State and report results omit `gmSource.path` and the `gm_path` column. Recompute results that depend on TLE velocity.
- **Breaking file change.** Read and write only schema 14. Keep original files and use a compatible build to open copies of earlier schemas, including 11–13. There is no automatic conversion. Use Scenario methods to create Rust objects. Commands still accept names and expose IDs as documented in the [control protocol](control-protocol.md).
- No new dependencies. Omitted starts select scenario start. Explicit zero means epoch. Previously missed masks or apertures can shorten or remove intervals.
- Limit requests to 64 additional constraints and access reports to 10,000 ordered, positive, non-overlapping intervals. Endpoints and durations can have more than three decimals. Empty reports keep headers and empty charts refuse to write.
- Reject a sensor tracking its own parent. If two distinct objects coincide at evaluation, an undefined tracking direction fails access with the time.
- Recompute states and trajectories derived from these SPKs. Unlisted files retain the mean J2000 assumption. Check the [input axes](coordinate-systems.md#j2000-and-icrf-frame-bias) before interpreting results.

### Validation

- Decoded, measured and visually reviewed all 12 PNGs. Added regression checks for relative links, descriptions, assets and credits in both languages.
- P2dt · Reproduced diagonal direction and radial projection errors. A separate Rust project checked 4,320 direction and rate cases and 36 matching library and read-only MCP report samples. Lean checked 48 scoped theorems and six output certificates.
- P2ds · Passed 91 format tests, eight engine safety tests and 16 MCP tests. Covered both encodings, mixed pairs, four time systems, one nanosecond, adjacent binary64 values and redacted diagnostics.
- P2dr · Remove and duplicate each of the 21 entries in both encodings. Check inherited and explicit frames, duplicate aliases, units, negative variance, underflow, minimum subnormal and trace redaction.
- P2dq · Audit 48 Lean claims and axioms. Test 16,384 encodings across every exponent, both signs and four fraction fields, plus singular boundaries and nonfinite inputs.
- P2dp · Rechecked 48 scoped claims and their axioms with Lean 4.7.0. Compared the single-step theorem returned by the previous read-only MCP with the new recursive result and retained the unproved status.
- P2do · Check directory restrictions, catalog substitution and unchanged saved bytes. Ephemeris, detached project and CLI/MCP comparisons to 11 position and 15 velocity components from JPL testpo.440 gave maxima of 1.4901161193847656e-8 km and 7.105427357601002e-15 km per TDB second.
- P2dn · Reproduce the missing class with over-depth arguments and compare all four task admissions to inline errors. Check web and read-only MCP schemas against the engine.
- P2dm · Check logs at pinned commits, release archives and the reviewed bundle. Cover missing inputs, changed text, candidate substitution, incorrect archives and invalid evidence.

- P2dl · Checked both four-stage Vanguard trials and offline replay using GFZ observations, IERS data and SpaceEnv 0.1.65. Audited UTC bins, window bounds and conversion identities with Lean.

- P2dk · Reproduced acceptance of rewritten English history and an unrecorded revision in both plans. Added checks for changed text, missing files, extra versions, revision, date, four review sections and line endings.

- P2dj · Reviewed changelogs at five pinned revisions and the origin and digests of two registry packages. Added tests for joint translation drift, prerelease suffixes and digest mismatches.

- P2di · Verified the SPK, time kernel and GM file. Six daily orientation checks passed. An independent Rust project compared one-hour arcs in each direction at one-second steps. Maximum endpoint position difference was below 4.41×10⁻¹¹ km. Lean audited differential attraction algebra and pressure scaling. See the implementation plan.

- P2dh · Verified 42 coefficient pairs against the raw GFC. Maximum difference from 24 independent potential gradient comparisons was 4.97×10⁻¹⁴ km/s² after correction. Debug and release checks, daily IERS replay and 60 Rust versus MCP states passed. Lean checked the single-term gradient projection. See P2dh.

- Checked 240 states from five ISS configurations, plus project and position requests before and after analysis over local mutual TLS. Chrome replay used real replies across ten viewport sizes.
- Checked projection and picking at rectangular edges, native surface coverage and scale changes. Inspected the local read-only ISS workspace at 1072×990, 1440×760 and 360×720 in Chromium, including dragging, playback, focus and restoration. Inspected native offscreen Vulkan renders.
- P2cd A separate Cargo consumer matched all 80,120 ET and rate bit patterns and inverse TAI fields before the switch. Retain the opt-in pinned-data replay and test iteration failure and DEBUG records.

- P2ci The workspace and an independent Cargo consumer checked surface equations and normals on nine bodies at 45 synthetic sites, each at two epochs.
- P2ch An offline copy without `formal` checked all 44 records, the interval model and the formula documentation.
- P2cg The engine and a separate Cargo project tested two COFs and four maps via live MCP. All 60 WMM2025 checks across 12 cases matched NOAA rounding for three components, horizontal and total magnitude. Replayed four orbital instants with predicted EOP.
- P2cf An independent Rust client and the engine checked US1976 and NRLMSISE-00 against a pinned executable. Four samples with synthetic drivers and predicted EOP replayed identically after shutdown.
- P2ce An external Rust client checked 4,100 synthetic, 321 reference and 12 DE440s states bitwise. Shared selection removed 120 differing components in the 321-state replay. Replayed 21,720 coordinate inputs, EPSG 9602 and JPL testpo.440.
- P2cc Replayed all 164 catalog rows and 32 typed identities through an independent Cargo consumer. Checked display order, schema 14 round trips, diagnostics and mismatched host states.
- P2cd Upstream Lean checks uniqueness under contraction and the rate of a differentiable solution. The private host exercised six local tests including isolation, revocation and project replay.

- P2ci Fix spurious velocity on fixed Mars sites and rejection of invalid public fields before inertial conversion. Checked `Stkcraft.spheroid_site` and its axioms.
- P2ch Test audit identity, duplicate axioms, claim substitution, false source digests, oversized data and repinned source changes.
- P2cg Checked denial, changed sources, time boundaries, missing states, units and DEBUG outcomes. Lean checked year fractions, differential energy bounds and unit relations.
- P2cf Reproduced three numerical discrepancies before the fix. Checked rejected steps, leap seconds, denied and missing inputs, changed sources, replay, DEBUG and WASM. Lean checked SI conversion, dissipation relative to air and the tolerance criterion.
- P2ce Lean checks recurrence, derivative, window and equatorial branch properties. Geodetic evidence binds the provider version and crate checksum. Workspace CI, WASM, knowledge, DEBUG outcome and external kernel checks passed.

- P2ce Reserve a fresh CLI test directory even after process ID reuse. Replayed two independent counters and verified that the prior file remained intact.
- P2cc The pinned Lean and mathlib4 audit rechecked 44 scoped records and six exact output certificates. Formula input hashes include the imported WGS84 values for geodetic operations. Knowledge version 110.
- P2cb Exercised per-pair denial, changed scope, stale revisions, incomplete covariance, delivery failures, trace redaction and the static module catalog with local Rust tests.
- P2ca A separate Rust consumer replayed 80,120 samples and the final knot across leaps, polar motion, forecast flags and coverage failures. Mathlib4 checked the real interpolation identity.
- P2bz Checked 28 policy entries, rejection of individual field changes, historic leaps and nanosecond round trips. A Rust consumer replayed 12 pinned states. Lean audited Stkcraft.module_epoch. Regression tests cover read-only MCP, camera and dependency boundaries.
- P2by Reproduced the right-button and portrait regressions first. Checked 480 projections using one ISS project, 15 archived frames and four objects. Also exercised desktop events, 33 Web tests including local archives, Chromium interactions and Vulkan snapshots.
- P2bx Replayed 38 lists and 96 adjacent pairs from five pinned ISS archives. An independent Rust consumer checked endpoints, engine and MCP output. Lean 4 with pinned mathlib4 checked the integer evidence. Tested missing, unsolicited and modified indexes.
- P2bw Replayed 123 rows in 38 lists from five pinned ISS replies. An independent Rust consumer checked engine and MCP results. Lean checked the integer theorem, five parent replies, five indexed replies and a combined reply. Checked seven native layouts and ten Chrome widths.
- P2bv Checked 95 pinned ISS replies, a combined request, stale or duplicate tracks, missing rows and mismatched edges. Seven native and ten browser screenshots matched their pre-migration bytes. Loopback mutual TLS recovery and cancellation passed.
- P2bu All 30 Web tests passed, including 95 pinned ISS replies. Checked ten browser viewport sizes, original Europe and CIO downloads, request conflicts, cancellation and local HTTPS/WSS reconnection.
- P2bt Replayed 95 digest-bound ISS responses with 260 window occurrences. The native lane matched all 156 retained and 104 excluded rows, including both original edges. Also checked 20 responses from empty sources, stale clicks, extreme inputs, unchanged CSV and ten panel widths.
- P2bs independent Rust and read-only MCP calls matched byte for byte on 95 offset replies and one combined reply from five ISS configurations. Lean/mathlib4 checked the integer interval theorem and 96 instances. Also checked 379 inverse-domain cases against original events, HTTPS/WSS reconnect and rejection of mismatched requests.
- P2br Passed 24 Web tests. Checked 54 archives, 162 lane cases, 480 windows and 204 pages. Recomputed combined filters with an independent Cargo project and read-only MCP. Tested offline browser playback, downloads and Rust client loopback HTTPS/WSS reconnection.
- P2bq Checked 162 lane cases, 480 windows and 204 pages against 54 archived Rust and read-only MCP responses. Exercised pagination, stale gestures, hiding, ordering, filters and CSV, and inspected narrow layouts and both themes.
- P2bp Verified 54 ordered pairs on five pinned ISS configurations. Independent Cargo and read-only MCP replies matched byte for byte. Lean 4 and mathlib4 checked all 54 integer instances and the general touching-boundary theorem.
- P2bo Replayed 44 pinned replies across 334 lane cases and 394 pages. Tested offline WASM in a browser and loopback HTTPS/WSS recovery in Rust. Two browser downloads matched byte for byte and passed fresh Lean 4 and mathlib4 instance checks.
- P2bn Compared native results with 44 archived Rust and read-only MCP replies across 334 lane cases, 621 groups and 394 pages. Checked cross-page seeks, hidden sources, keyboard input, rollback and narrow layouts in both themes.
- P2bm An independent Rust consumer and read-only MCP agreed byte for byte on 44 grouped ISS replies across 334 lane checks. Tests cover native tasks, in-process recovery, index tampering and existing archives.
- P2bl Checked 2,184 lane cases covering 96 boundaries in five ISS configurations. An independent Rust consumer checked 42 Lean instances across seven responses and six rule settings, comparing 318 lane results.
- P2bk An independent Rust consumer and read-only MCP reproduced 20 ISS replies. Checked 152 lane selections and 162 pages. Lean checked 20 selections. In-process service tests covered cancellation and recovery. Three consecutive browser downloads matched their respective archives byte for byte.
- P2bj Compared 152 lane selections over 162 pages from 20 ISS replies. Lean checked all 20 archived selections. Inspected seven widths and both themes on Windows Vulkan.
- P2bi Ran 240 queries and 1,824 lane comparisons across five ISS archives. An independent Rust client and read-only MCP agreed byte for byte on 20 replies. Lean checked ordering, count, duration decomposition and partition accounting.
- P2bh Checked five ISS replies, five indexed Rust/MCP archives, 445 bound cases and 3,365 lane comparisons. Offline browser replay covered two themes and four widths. Both downloads matched the original digests.
- P2bg checked 31 lanes, 117 rows and 36 filtered pages in four ISS archives on Windows. An independent Cargo project reproduced the 79 selections and lane totals. Checked a 1 ns boundary, hidden tracks, paging, reset and full CSV. Inspected four widths across dark and light themes. Lean rechecked the selection theorem.
- P2bf checked 123 rows in 38 lanes on Windows and Linux x64 using 445 queries at observed durations and adjacent 1 ns bounds across five ISS archives. An independent Cargo project reproduced all five originals byte for byte after removing the index. Lean checked numbering, order, inclusive bounds and totals. Tested read-only MCP and web responses and checked ARMv7 and WASM compilation.
- P2be rechecked 95 adjacent spans and 55 merged runs across five ISS archives on Windows and Linux x64. Lean checked five partition declarations. Rust and Lean both rejected two shifted copies with unchanged totals. Tested read-only MCP and checked ARMv7 and WASM compilation.
- P2bd passed theorem and axiom checks on pinned Lean 4.7.0 and mathlib4. Compared 88,384 boundary calculations per platform and replayed five ISS archives on Windows and Linux x64. A separate Cargo project checked 123 durations and the original certificate bytes. Tested read-only MCP and checked ARMv7 and WASM compilation.
- P2bc independently reconstructed five ISS archives. Lean checked 123 source and derived intervals in 38 series with empty axiom lists for all five declarations. Verified the certificates from a separate Cargo project, exercised read-only MCP and ran archive tests on Windows and Linux x64. Checked ARMv7 and WASM compilation.
- P2bb reproduced a completed notice after 413 on an ISS clip and a YARL track. Tested exact fit, one byte short, HTTP first, event first, repeated downloads, reconnection and cancellation.
- P2ba reproduced late acceptance, replaced-result adoption and loss of the prior display. Five ISS results matched P2ay byte for byte on Windows. Tested on Linux x64 and in an offline WASM preview. Checked the shared API for Linux ARMv7.
- P2az reproduced premature publication on the ISS clip. Five queries matched the P2ay bytes through Rust and read-only stdio, both synchronous and asynchronous. Checked edits, cancellation, expiry, repeated retrieval, count and byte budgets. MCP compiled for Linux x64, Linux ARMv7 and WASM.
- P2ay compared four ISS cases through an external Rust crate, read-only MCP, desktop and Web. Checked tracks and distinct members on both sides of each point, no threshold, hidden tracks, reordering, gaps and simultaneous clipping. The new finite-set lemma passed pinned mathlib4 and axiom checks.
- P2ax checked native windows with the P2aw ISS projects and read-only MCP captures. Tests covered pointer and keyboard input, mismatched filters, reordering, recomputation, scene edits, empty and aggregate tracks. Native rendering was inspected in light and dark themes and at narrow widths.
- P2aw checked four ISS runs with an independent Rust consumer and read-only MCP. The 15 source tracks contained 48 windows, 89 crossing edges and 7 clipped edges. Browser replay covered filters on the same site, keyboard navigation, narrow screens and empty results.
- P2av compared six runs from a separate Rust consumer and two archived ISS responses. Browser replay covered desktop and narrow widths, keyboard navigation, zero matches and downloaded files. Both file digests matched their references.
- P2au replayed both P2at archives in native Rust and browser WASM. Four tracks had 26 windows and seven two-site intervals. Three tracks had 18 windows and none at two sites. Swapped filters, stale epochs, incorrect totals and obsolete payloads failed validation.
- P2at replayed ISS ephemerides and IERS A in separate three-site cases with and without overlap. A separate Rust consumer checked elementary intervals at thresholds 1, 2 and 3, read-only MCP, CLI and CSV. Checked both desktop languages with four tracks, Lean axiom dependencies and 361 LLA samples.
- Three P2as regressions failed before the fix. The access and formula suites passed 133 tests, targeted engine suites passed 45 and the knowledge pack passed nine. The three-site NASA ISS OEM run covered 18 windows and 36 edges. The largest midpoint difference from a separate same-model search was below 0.302 ms. An independent Rust consumer, read-only MCP and CLI agreed on YARL access and AER.
- Two analytic counterexamples failed before the fix. The access and formula suites passed 123 tests, plus 14 engine unit tests, 30 integration tests and nine knowledge tests. For 36 edges at three sites, midpoint differences from an independent root calculation were at most 0.302 ms (rounded up). An independent Rust consumer, read-only MCP and CLI agreed on YARL access and AER.
- P2aq passed 15 targeted scenario and engine tests and nine knowledge pack tests. An independent Rust consumer, CLI and read-only MCP agreed on all 361 ISS OEM samples at 240 s spacing. Old digests failed before file creation. An independent ellipsoid normal solution checked the geometry.
- P2ap rebuilt and audited 41 scoped propositions and six outputs. An independent Rust consumer checked the EPSG 9602 WGS84 reference point, 361 ISS Earth-fixed positions and rejection of the ambiguous case. Replay retained the saved UT1 and polar motion prediction policy. Consolidated duplicated test catalogs after manifest tests detected missing references in their fixtures. P03 integer coefficient tests cover five integral Julian century arguments centred on J2000.
- P2ao rebuilt the pinned Lean 4 and mathlib4 proofs and audited axioms for 36 scoped theorems and six outputs. An independent Rust consumer compared 1,441 two-body epochs. Engine checks replayed 361 ISS initial states. Read-only MCP checks matched 36 formula IDs, statements and input digests.
- Pinned mathlib4 checks eleven triple-angle interval steps and rational inequalities for an absolute angular error at most 10⁻¹⁵ rad on the exact binary triple. Lean checks the claim type and axioms after Rust replay. Tests reject adjacent bit patterns, branch changes and tighter requirements.
- Lean rechecked 30 declarations and their axioms. Analytic edge regressions failed before the fix. 361 pinned NASA ISS states were reconstructed and compared with independent Cartesian RK4 at ±60 s. An external Rust consumer checked 1,441 TwoBody evaluations using Vallado case 00005 inputs, bisection and true-anomaly geometry. These comparisons test internal consistency.
- P2al ran the scoped Lean build with per-theorem axiom checks, the mathlib library tests and a separate Cargo consumer. The WGS-72 equatorial counterexample failed before the fix. On 361 NASA ISS OEM positions in ITRF, two five-point gradient steps (0.5 and 1 km) differed from analytic acceleration by at most 4.914e-14 km/s² per component. The strict gate correctly refused the unresolved claims.
- Replayed pinned NASA ISS OEM, IERS A and CIO data. Compared 361 independent ellipsoid inversions and differenced positions at 359 interior epochs. A standalone Cargo consumer checked all 17 columns against MCP and CLI. A rotation change blocked stale export. Checked both Windows themes, a narrow inspector and timeline seeks.
- Windows release-mode library tests passed for the desktop UI (225) and browser (2), including external inputs. Inspected both themes and narrow layouts. Recomputed the full day of ISS passes at three stations over read-only MCP for P03 and IERS CIO. Each output matched its own archive byte for byte. GUI unit tests now isolate recent projects from desktop settings.
- Checked 361 ISS nodes, 359 interior velocity derivatives, 18 windows and 36 edges over three sites. Ran 80 optional tests plus the release day replay. A separate Rust consumer checked MCP, HTTPS, CSV and matrices. Reviewed light and dark Chinese and English layouts, pointer interaction, WASM static checks and Linux cross-checks. See P2ai.

- P2ah checked SOFA Earth Attitude example 5.6 and the pinned ISS inputs. Two scans each found 36 edges. Maximum difference from the separate calculation at the default tolerance was 0.037264 seconds. See [P2ah verification](superpowers/plans/2026-12-21-mission-foundations.md#p2ah-verification).

- P2ag used the pinned ISS project and IERS A table to check two runs, resume, cancellation and older service compatibility. Browser and independent Rust client results matched the P2ae archive byte for byte. See [P2ag verification](superpowers/plans/2026-12-21-mission-foundations.md#p2ag-verification).

- [P2af verification](superpowers/plans/2026-12-21-mission-foundations.md#p2af-verification) records Chrome on Windows, an independent Rust client rerun, disconnection and stale-task checks, 75 optional tests and Linux cross-checks.

- [P2ae verification](superpowers/plans/2026-12-21-mission-foundations.md#p2ae-verification) covers four analyses on a 24-hour ISS project across HTTPS, CLI and MCP, authorization, lost acknowledgments and cancellation.

- [P2ad verification](superpowers/plans/2026-12-21-mission-foundations.md#p2ad-verification) covers a standalone Rust package, 61 ISS source nodes, three interfaces, cancelled exports and four compile targets. Reproduced and regression-tested a closed stdout reader on Windows.

- [P2ac verification](superpowers/plans/2026-12-21-mission-foundations.md#p2ac-verification) records two regressions, an external Rust crate, release CLI, read-only MCP, 26 JPL DE440 reference components, native UI inspection and four compile targets.

- [Three-station checks](superpowers/plans/2026-12-21-mission-foundations.md#p2ab-verification) covered 4096 finite sets, 52 source boundaries with NASA ISS and IERS inputs, the native timeline and independent Rust and read-only MCP replay.
- [P2aa verification](superpowers/plans/2026-12-21-mission-foundations.md#p2aa-verification) covers session isolation, timed waits, expiry and cancellation. A separate Rust client reproduced 11 ISS results and cancelled a twelfth request through optimized read-only MCP on Windows.
- [P2z verification](superpowers/plans/2026-12-21-mission-foundations.md#p2z-verification) covers 361 NASA nodes, 31 ECEF velocity differences, 147 range-rate samples over four layers, a separate Rust consumer and Windows read-only MCP.
- [P2y](superpowers/plans/2026-12-21-mission-foundations.md#p2y-verification) checked times with the IERS leap, a separate Rust consumer, MCP processes and native UI. All four layers and four CSVs matched the P2x archive. MCP passed compilation checks for four targets.
- [P2x](superpowers/plans/2026-12-21-mission-foundations.md#p2x-verification) checked 18 rate boundaries at three steps against independent bisection of differenced distances from the same positions. Maximum difference was 0.456133 ms. Verified four layers on Windows with native UI, a separate Rust consumer and MCP. Checked MCP compilation for Windows x64, Linux x64, Linux ARMv7 and WASM.
- [P2w](superpowers/plans/2026-12-21-mission-foundations.md#p2w-verification) checks centered position differences, both velocity constraints, four-plane boundaries, 3D corners, project reload and MCP retargeting with pinned public inputs.
- [P2v](superpowers/plans/2026-12-21-mission-foundations.md#p2v-verification) checked independent four-plane boundaries, 3D corners, lane colors and Rust/MCP reloads with pinned NASA ISS, IERS and ILRS inputs.
- [P2u](superpowers/plans/2026-12-21-mission-foundations.md#p2u-verification) checked six YARL windows, independently solved nadir edges, three-layer replay and Rust/MCP orbit CSV output using pinned NASA ISS ephemerides, IERS predictions and approximate ILRS site coordinates.
- The pinned ISS and IERS run matched 90 near-peak cases and 54 full-day window comparisons against independent position-only roots. Checked station masks, mounted sensors, layer order and compact mode, stale previews and Rust versus read-only MCP CSV.
- P2s decoded map, orbit and 3D PNGs from the pinned ISS OEM and IERS files, compared them with read-only MCP and interpolated the source columns independently at 2026-12-18 12:04 UTC. Checked the prediction boundary, digest mismatch, missing files, coverage, absent interpolation, project hard links and both desktop languages.
- P2s compared control and CLI images in an independent Rust project. All 960×600 pixels matched. Passed 1261 regular tests and 41 additional tests. Checked the MCP library for Windows x64, Linux x64, Linux ARMv7 and WASM. Regenerated knowledge pack 62 and checked both index entries.
- Compared 72 event times over 18 passes at three sites using NASA ISS OEM and predicted IERS data. Checked against a position-only search and Gaussian quadrature, tested table and lane seeks and stale input rejection, and inspected both desktop languages. See [P2r verification](superpowers/plans/2026-12-21-mission-foundations.md#p2r-verification).
- Checked 196 samples in 18 computed windows with NASA ISS OEM, daily IERS data and three sites. Also checked signs, singularities, stale input rejection, CSV, chart output and pointer seeks. Inspected Chinese dark and English light desktop views. See [P2q verification](superpowers/plans/2026-12-21-mission-foundations.md#p2q-verification).
- Checked the pinned Bulletin A knot at MJD 61342 and both half-second offsets, NASA ISS OEM states in six celestial frames, sites and a tracking target. Inspected Chinese and English tracks and reports on Windows. Checked the read-only MCP skill, three tracks, prediction flags and unchanged project digest. The MCP library passed compile checks for WASM, two Linux targets and Windows GNU. Compared nine MCP values with integer-weight interpolation of raw columns.
- [P2o](superpowers/plans/2026-12-21-mission-foundations.md#p2o-validation) compared an independent Cargo client, stdio and direct engine calls on Windows. Pinned NASA/IERS inputs reproduced 18 windows at three stations. The MCP crate passed Linux x86_64, ARMv7, Windows GNU and WASM target checks.
- Compared all 20,031 populated Bulletin A rows with Astropy, sampled 25 leap days and replayed 18 ISS access intervals across three stations. See [P2n](superpowers/plans/2026-12-21-mission-foundations.md#p2n-validation).
- On the pinned ISS OEM replay, 144 forward and reverse jumps matched station and full-precision TAI minute values from prior CSV exports across solo, hidden and restored states. Checked native Chinese dark and English light frames.
- Verified the CCSDS 502.0-B-3 source digest. First physical pages for six terms matched independent extraction across 221 pages. Loopback checks covered document selection, redirect refusal and command-shaped replies. See [acceptance notes](superpowers/plans/2026-12-21-mission-foundations.md).
- Replayed a saved three-site view with the same NASA ISS OEM. Eight JSON results matched across CLI, control and read-only MCP. All three GUI CSV files and the interval sets matched. A different site's digest triggered `stale_analysis`. Project and existing CSV digests were unchanged.
- [Navigation verification](superpowers/plans/2026-12-21-mission-foundations.md#p2j-navigation-verification) reused the NASA ISS product and three sites for 266 event visits, 36 steps and 18 reverse wraps. Additional checks cover leap seconds, edge layout and duplicate names. This verifies interaction, layout and arithmetic only. STK agreement remains unmeasured.
- [Range verification](superpowers/plans/2026-12-21-mission-foundations.md#p2i-range-and-playback-verification) reused the P2h NASA ISS product and three sites. Checked 74 endpoints across 18 station windows and 19 network gaps, with independent rational arithmetic for 18 wraps. Inspected Chinese dark and English light layouts. Checks cover interaction and playback arithmetic only. Real pass accuracy and STK agreement remain unmeasured.
- [Access report verification](superpowers/plans/2026-12-21-mission-foundations.md#p2h-access-report-verification) used digest-pinned NASA ISS ephemeris, three ILRS sites and zero EOP. Checked 18 windows, 21 gaps, 36 seeks, CSV, SVG and PNG. The maximum absolute edge difference against an independent ERFA and SciPy scan of shared inputs was about 0.038 s. A finite scan can miss short events. Real pass errors and STK agreement are unmeasured.
- [Orbit report verification](superpowers/plans/2026-12-21-mission-foundations.md#p2g-orbit-report-verification) used digest-pinned NASA ISS XML with zero EOP. Across 1,655 rows, independent ERFA and SciPy recomputation on shared inputs gave maximum absolute component differences of about 1.82×10⁻¹² km and 1.08×10⁻¹⁴ km/s. Checked native seeks, CLI and control channel exports, four SVGs and four PNGs. Separate tests cover small scales and multiple satellites. Observed orbit errors and STK agreement remain unmeasured.
- [AER checks](superpowers/plans/2026-12-21-mission-foundations.md#p2f-aer-verification) used NASA ISS ephemeris and three ILRS sites. Checked 18 windows, 196 rows, 588 SVG points, 525 segments and 588 PNG point centers. Recomputed projections independently on shared ECEF states. No validation against measured passes or STK.

- [Interval verification](superpowers/plans/2026-12-21-mission-foundations.md#p2e-interval-verification) used NASA ISS XML and three ILRS sites with zero EOP. Checked 18 union intervals, an empty intersection, 19 gaps including both ends, 37 CSV data rows and seeks. Two conditions at GODL exercised a nonempty intersection. The 4,096 discrete inputs verify set logic only.
- [Selection verification](superpowers/plans/2026-12-21-mission-foundations.md#p2d-selection-verification) checked nine cross-panel picks, three site reports and the PNG signature after reopening. Regressions cover same-name replacements, late results, coincident markers, keyboard and scaling.
- [Named view verification](superpowers/plans/2026-12-21-mission-foundations.md#p2c-replay-verification) used NASA ISS ephemeris data to check three rows, 36 endpoints, events and CSV after reopening. Missing data, cancellation, stale definitions and a corrupt later row yielded no partial results.
- In the [three-station check](superpowers/plans/2026-12-21-mission-foundations.md#p2b-track-verification), all 18 ISS XML windows matched fixed and adaptive TCP results. All 54 clicks reached the original offsets. Checked CSV data rows, the zero EOP warning and native screenshots in two languages. STK agreement and errors against observed passes remain unmeasured.
- Five two-connection trials using the same ISS ephemeris reduced median independent state-query latency from 1174.581 to 39.202 ms. Both builds returned identical access responses, CSV, SVG digests and errors. Peak native process working sets were 403.2 and 413.5 MiB. Tested undo, stale GM, cancellation, disconnect, sampling edits and intervening project saves. See [methods and limits](superpowers/plans/2026-12-21-mission-foundations.md#p2a-measurements).
- Checked 5,403 nodes and 5,402 midpoints for each of two digest-pinned NASA ISS products. No TAI mismatch after reopening. Explicit cubic Hermite agreed with independent ERFA and SciPy calculations within 3.477e−10 km and 4.354e−12 km/s per component. Checked source hashes, round trips, singleton data, short gaps, numerical instability, a native screenshot and two separately serialized 3.0 XML documents. See [reproduction details](superpowers/plans/2026-12-21-mission-foundations.md#oem-measurement-and-reproduction).
- Compared 53 distinct windows for historical 25544, 00005 and 06251 at seven settings against external SGP4, ERFA and Brent calculations. All 371 adaptive matches were one-to-one with no misses or extras. Maximum absolute boundary errors were 0.019496 s at 0.05 s tolerance and 0.229447 s at 0.5 s tolerance (rounded up). The 300 s fixed grid missed two ISS passes. See [comparison protocol](superpowers/plans/2026-12-21-mission-foundations.md).
- All 228 TEME components passed the preset limits over 38 published times for 00005 (72 h) and 06251 (48 h). The largest position component residual across both cases fell from 0.1239255 km on 8abbf63 to 1.11405e-8 km. The largest velocity component residual fell from 1.34503e-4 to 4.96644e-10 km/s. See [scope and reproduction](superpowers/plans/2026-12-21-mission-foundations.md).
- All 12 cases in `cargo test --workspace mission_pair` passed. Inspected native access screenshots in Chinese dark and English light themes. All 28 Goldstone to ISS demo windows matched CSV starts, stops and durations, totaling 146.5390625 minutes. A simulated drag, apply and undo restored the original settings. At 0.05 s tolerance the 300 s fixed grid found 26 windows and the 5 s grid found 28.
- The `mission_foundation` tests passed. A child process reproduced stack overflow on a sensor cycle in the previous implementation. After rename and reload, both directions of a synthetic straight pass had a maximum absolute boundary error of about 0.002093 s against the closed form, within the specified 0.01 s. All 194 intervals across seven settings matched 8abbf63 by positive overlap. The largest boundary shift was 0.46875 s.
- Rejected an actual schema 13 demo with an unchanged file hash. After station and satellite renames and a schema 14 reload in another CLI process, all 50 sensor intervals and all three related IDs matched. See the [reproduction steps](superpowers/plans/2026-12-21-mission-foundations.md).
- `cargo xtask ci` passed with 1,237 regular tests. All 32 optional cases passed separately, including five GPU checks. Diagnostic tests now reserve fresh directories to prevent reused process IDs from mixing old logs into new cases. Compared with JPL `testpo.440`, maximum absolute Earth-to-SSB component residuals were 5.96e-8 km (11 positions) and 7.11e-15 km per TDB second (15 velocities). Both the Rust reader and CLI were checked.

### Limitations

- P2dt · Synthetic scaling checks do not measure orbit accuracy. Unit norm, planar velocity and normal-foot identities leave inverse branches, singularities, floating-point errors and STK agreement open.
- P2ds · Strict replay requires independent trusted pins. No rounding tolerance, transfer over MCP, service verification, calibration or STK measurement.
- P2dr · Scope is the OPM Cartesian state and covariance subset. Parsing does not transform frames or certify positive semidefiniteness or calibration. The independent service and STK remain unmeasured.
- P2dq · The theorem assumes finite fields. Rust bit extraction, rejection of nonfinite values, indexing, in-place operations, integer execution and statistical calibration remain open. Service and STK measurements are pending.
- P2dp · Binary decoding, scale choice, array indices, in-place updates, integer library implementation and statistical calibration remain open. Independent service and STK comparisons are pending.
- P2do · The comparison covers selected Earth components relative to the solar system barycenter within DE440s coverage. No STK measurement, new model or broader formal evidence.
- P2dn · This checks interfaces. The list grants no access. No STK comparison, model change or expansion of formal claims.
- P2dm · Checks local evidence against the current build. Deployment, access rights, branch freshness, physical accuracy and whole-algorithm proofs remain outside this review.

- P2dl · Retrospective only with complete centered support. The host supplies solar hour angle. Replay uses a USNO approximation. Density and orbit accuracy remain unmeasured. No end-to-end proof.

- P2dk · File digests check consistency. Translation, scientific rationale and validation results still need human review. Keep the Git commit to distinguish builds of one plan revision.

- P2dj · Offline checks validate consistency with reviewed inputs only. External service availability, authorization and scientific accuracy need separate verification.

- P2di · Geocentric geometric ephemeris, TT-rate approximation and spherical Earth occultation only. Sun and Moon positions in standalone `propagate` are analytic previews. Whole trajectories remain unproved and STK comparisons unmeasured.

- P2dh · Static tide-free truncation outside the reference sphere only. Whole trajectories remain unproved. STK accuracy is unmeasured. Standalone zero EOP is approximate.

- Web 3D currently covers Earth-fixed positions. The texture is illustrative. Server state latency affects playback speed. Browser replay and Rust mutual TLS checks ran separately.
- Desktop uses egui and the existing read-only Web client uses browser controls. They share the workspace model. Editing permissions, widgets and rendering still differ. Zoom cannot add detail beyond the source texture.
- P2cd Results do not certify binary64 rounding, model accuracy, production login or STK parity. Geometric kernel record integration remains open.

- P2ci One new scoped theorem. All 45 registered algorithms lack whole-implementation proofs. Catalog spheres do not model measured terrain. A missing rotation still prevents owner-fixed state resolution.
- P2ch Pin an independent proof release before removing local theorems. All 44 registered algorithms lack whole-algorithm proofs.
- P2cg Trusted host interface only. Production account authorization, cross-client equivalence and whole-model accuracy remain unverified. Geographic radiation mapping is unavailable.
- P2cf Read-only experiments only. Production authorization, magnetic and radiation integrations, model accuracy, full algorithm proofs and STK parity remain unverified.
- P2ce See P2ce for scope. SCI-027 stays open. Floating-point error bounds, full algorithms, variable-length PCK support and STK parity remain unverified.
- P2cc Replay verifies preservation of existing data. It establishes no new accuracy, terrain, ephemeris coverage or formal proof of physical parameters.
- P2cb Structural validation and local mock delivery only. No spacesafety source, transport, project export, covariance definiteness check or risk computation. The private host must enforce live consent.
- P2ca Only UT1 interpolation switched. ET conversion and rate comparison remain open. No full Earth orientation accuracy claim.
- P2bz Bindings describe integration only. Environment service, safety licensing, standalone proof releases and official cross-host project grants remain pending. Integer proofs do not cover whole conversion algorithms or physical accuracy.
- P2by The comparison covers display geometry on matching Earth-fixed axes. IERS A includes predictions. Native GPU and Web CPU presentation still differ. Web access remains read-only. No STK equivalence measurement or Lean proof of camera behavior.
- P2bx Excludes scenario margins and zero gaps. Earliest on a tie is a local rule. Archives contain no touching rows or tied gap extrema. The integer proof does not establish physical accuracy, Rust correspondence or STK parity.
- P2bw Spans include internal gaps. Earliest-on-tie is a local convention. The multi-row archives had no tied extrema. Rust correspondence, physical accuracy and STK numerical agreement remain unverified.
- P2bv A shifted window does not establish visibility. Lean covers the integer model and selected instances. Rust tests check solver minutes and UI bindings. Numerical agreement with STK remains unmeasured.
- P2bu Browser tests used archived solves and corresponding project states. Transport used a separate Rust client and loopback mutual TLS. Production sign-in, deployment and STK accuracy were outside these checks.
- P2bt The derived lane is temporary and does not establish visibility at shifted times. Native replay checks agreement with the Rust and MCP results.
- P2bs derives schedules only. Visibility at shifted times, physical accuracy, full Rust refinement and STK numerical agreement remain unverified. The P2bs Web client rejects responses carrying this index.
- P2br Browser mutual TLS reconnect and recovery across server restart remain untested. Lean checked 54 pair instances and one combined filter instance for reported integer intervals only. Full Rust refinement, event completeness and STK numerical agreement remain unverified.
- P2bq Combined CSV still excludes differences. Display precision does not establish physical accuracy. See P2br for Web projection and reconnect.
- P2bp See P2bq for native controls. No observed pair in the archive has an exact handoff. Event completeness, physical accuracy, Rust refinement and STK numerical agreement remain unverified.
- P2bo Live browser authentication and public network transport remain untested. Proofs cover reported integer intervals. Physical accuracy, full Rust refinement and STK numerical agreement remain unverified.
- P2bn Grouping only changes the display. Exclude internal gaps from lane totals. See P2bo for Web controls. Archive proofs cover reported integer intervals only. No STK numerical comparison is available.
- P2bm Equality and filter order are project conventions. Grouping is currently available through Rust and command interfaces including MCP. Offline proofs check reported integer results. Physical accuracy, full refinement and numerical agreement with STK remain unverified.
- P2bl Grouping leaves coverage unchanged. Equality and filter order are local conventions. STK numerical agreement is unmeasured. Instance proofs cover reported integers only. All 44 registered algorithms still lack full refinement proofs.
- P2bk Browser tests used local WASM replay. Live browser HTTPS/WSS integration remains unchecked. Proofs cover reported integer intervals and selections. All 44 registered algorithms still lack full refinement proofs. STK numerical agreement is unmeasured.
- P2bj First and last controls are native. Web integration follows in P2bk. Instance proofs cover reported integer intervals and selection only. Same-scenario STK measurements and full Rust refinement remain pending.
- P2bi Applying duration bounds before the first or last cut is a local convention. Same-scenario STK measurements and UI controls remain pending. Event completeness, physical accuracy and full Rust refinement are unverified.
- P2bh Filtering uses solved intervals. Live reconnection was not measured. The Lean proof covers the selection rule. Physical error, event completeness, whole-program Rust refinement and numerical comparison with STK remain unverified.
- P2bg uses existing estimated endpoints. See P2bh for web controls. Rust refinement and event completeness remain unproved. STK numerical equivalence is unmeasured.
- P2bf covers ordered lists of integer widths. Source classification, event completeness and Rust refinement remain open. Filter controls are pending. STK numerical equivalence is unmeasured.
- P2be covers the supplied TAI integer endpoints and two lane tags, with up to 128 merged runs per offline instance. Tag classification, event completeness and Rust refinement remain open. STK numerical equivalence is unmeasured.
- P2bd proves a model with signed endpoints and an unsigned starting total. Source syntax checks leave compiled behavior open. All 44 registered algorithms lack full proofs. Physical accuracy and STK equivalence remain unmeasured.
- P2bc proofs cover the supplied integer endpoints, widths, order, sums and coverage plus gaps. The offline proof batch accepts up to eight archives and 128 intervals per file. It does not prove extraction, classification, physical accuracy, STK parity or Rust refinement. All 44 registered algorithms still lack full proofs.
- P2bb uses per-test byte limits with original data. No actual 32 MiB timeline, live network transfer or new numerical accuracy evidence.
- P2ba exercises the service in process. No live mutual TLS reconnection, ARMv7 transport run, STK comparison or physical accuracy measurement. Lean checks cover selected statements. The strict algorithm gate remains open.
- P2az timings are single Windows runs. The byte test exercised retained replies. No single timeline response reached 64 MiB. No live remote session, STK measurement or new physical accuracy evidence. The strict proof gate remains open.
- P2ay explains detected windows only. The finite-set lemma leaves sorting, quantization, implementation correspondence and physical accuracy open. The strict algorithm gate still fails. Browser checks used local replay. No live HTTPS, mutual TLS or STK run.
- P2ax search radii assume crossings within their brackets. Model error, missed events and STK accuracy remain unverified. No live mutual TLS run or new whole-algorithm proof.
- P2aw checks detected windows only. ILRS positions are approximate and IERS A includes predictions. Physical accuracy, missed events, STK comparisons and live mutual TLS remain unverified. Formal evidence retains its existing scope.
- P2av used local WASM replay. No trusted same-origin service was connected for a new online task or mutual TLS run. The station coordinates are approximate and the IERS A inputs include predictions. No new STK measurement or formal proof.
- P2au browser checks used an offline replay page. Mutual TLS, online tasks and actual downloads were not retested. Response consistency does not establish observational accuracy or STK parity.
- P2at checks integer accounting after quantization. The cases use approximate sites and predicted polar motion and UT1. There are 44 scoped theorems and zero complete algorithm proofs. Physical accuracy, detection completeness and numerical agreement with STK remain unverified.
- P2as passes the Lean axiom audit for 43 scoped theorems. Zero complete Rust algorithms have a correspondence proof. Bounds require the matching events to lie inside their brackets. Track totals still use floating minutes. Inputs include predicted polar motion and UT1. Search completeness and STK agreement remain unverified.
- Lean checks scoped real results including the constrained quadratic minimum and vector decomposition. Full implementation proofs remain open for 41 registered algorithms. Finite sampling may miss events. Inputs include predicted polar motion and UT1. STK agreement remains unmeasured.
- ISS replay includes predicted polar motion and UT1. Agreement across interfaces checks implementation and evidence transport. Projection references do not prove the frame chain or floating-point implementation. STK numerical agreement remains unmeasured.
- All 41 public formula functions have bindings. Other modules, private algorithms, macros and methods still require inventory. A unique normal multiplier gives no convergence or floating-point guarantee. The classical projection omits complementary terms. Zero complete algorithm proofs.
- The P2ao bound of 10⁻¹⁵ rad covers eccentric anomaly for six exact triples of bit patterns. No complete algorithm proof is available. Strict checks still list five unregistered frame functions. Orbit error and STK parity remain unverified.
- One equation output only. Conversion of the printed elements, other inputs, the whole Rust algorithm, physical orbit accuracy and STK parity are outside this theorem.
- The residual theorem needs a justified error budget on the same anomaly branch. Binary64 rounding and complete executable refinement remain open. Eleven public formula helpers remain unregistered. No physical orbit prediction or STK parity claim.
- P2al verifies 27 mathematical statements and zero complete executable algorithms. Twelve additional public formula functions await registration. The external inventory and error bounds remain open. The Lean build uses cached upstream modules. Scalar-potential comparisons test implementation consistency only. No STK oracle or physical accuracy claim.
- Tracks cover Earth sites, TLE, Earth OEM and their sensors. The ISS run uses predicted polar motion and UT1. Velocity direction is distinct from attitude. Terrain clearance, mean sea level altitude, UTM and MGRS are outside this report. STK and cross-platform numerical agreement remain unverified.
- Native menus accept optional external monochrome VI masters, excluded from distribution. The window, welcome and About screens retain the existing albatross artwork. Browser captures show a static panel from an archived report. STK equivalence remains unverified.
- Polar motion and UT1 are predictions. Operational CIO omits observed pole offsets. Reference calculations share components and sign searches can miss events. AreaTarget, Constellation, Chain, Coverage, Planet and Star lack independent editable instances. Other platforms and numerical or performance claims against STK remain unverified.

- P2ah uses the nominal celestial pole in comparison mode. Missions retain four-term nutation. Differences include both model and solver effects. STK agreement remains unmeasured.

- P2ag keeps the latest 64 observed notifications for the retained task. They do not measure percentage complete and do not survive a service restart. Numerical differences from STK remain unmeasured.

- P2af covers the same-origin read-only timeline. Browser changes affect display only. Durable tasks, offline Workers and other browsers remain unverified. Earth orientation includes predictions. STK numerical accuracy remains unverified.

- P2ae ran over loopback on Windows x64. One identity per process, no recovery across restarts. Public deployment, browsers, WSS, durable artifacts and numerical STK comparison remain unverified.

- Tasks are connection-local. Local WASM execution is synchronous. Desktop still takes short engine locks. Remote transport and durable artifacts remain pending. Node differences do not establish orbit accuracy or STK parity.

- Managed loading uses host-selected directories and manifests. Sources persist for the engine lifetime. STK numerical parity remains unverified. WASM has no native kernel directory access.

- Concurrent access covers one directed hop with a common endpoint. Sites are approximate and Earth orientation includes predictions. Physical accuracy and STK agreement are unverified.
- Each engine has one background slot. Tasks live in memory for the current connection only. Use `tasks/get` to stay interactive because `tasks/result` waits for a terminal state.
- Cartesian tracks accept Earth sites, TLEs, Earth OEMs and sensors centered on them. Limit each request to 7 days and 10000 points. Node round trips and velocity differences leave true orbit accuracy and STK agreement unverified.
- Explicit periods require nanosecond round trips through minute offsets. The editor requires UTC display support. Reanalysis needs source coverage. MCP edits remain in memory. Runtime verification covers Windows only. STK agreement remains unverified.
- Inputs include predicted Earth orientation and an approximate site. The rate is simultaneous and geometric. Sampling can miss events. Tolerance applies to time and edge samples can lie just outside rate bounds. STK parity remains unverified. Runtime tests cover Windows. MCP timeline edits stay in memory.
- Geocentric nadir is an idealized pointing law. Fixed and tracking modes retain the local Earth horizon. Instrument calibration, vehicle attitude, displaced mounts and numerical agreement with STK remain unverified. The 3D view shows only the boresight if either rectangular half-angle reaches 90°.
- Only zero offset was checked. Cone half-angles are test settings. No ISS instrument calibration or observed passes were used. SPK mounts, offsets, attitude dynamics and numerical agreement with STK remain unverified.
- The peak thresholds are stress inputs. The independent check shares ECEF positions and the EOP values are predictions. Multiple turns between probes can still escape discovery. STK accuracy remains unverified.
- The record covers Earth orientation at one instant. Image metadata can be removed or edited and cannot establish trajectory completeness. Window captures and standalone charts have no such record. GPU execution on other operating systems and numerical agreement with STK remain unverified.
- Summaries require a fixed Earth observer and use simultaneous geometric states. Finite steps may miss multiple reversals. Refinement width does not establish physical accuracy. STK agreement is unmeasured. The summary series has no standalone chart export.
- Only simultaneous geometric rates for stationary ground observers are supported. The finite differences share the same ephemeris and Earth-fixed transformations. Site locations are approximate and EOP includes predictions. Tracking accuracy, signal propagation and STK agreement remain unverified.
- The model retains truncated nutation and one-second central differences. Interval products conservatively include daily knots between samples. The reference lane gives point quality. Approximate site coordinates and predicted values were used. Agreement with observations and STK remains unverified.
- MCP operates on local streams. Runtime behavior on other operating systems and in browsers and STK agreement remain unverified.
- The ISS dates use predictions. The 25-position comparison with ERFA still shows metre-scale differences. Neither STK equivalence nor measured pass accuracy is established.
- Solo applies to one access source. The scenario ruler and numerical profiles remain visible. Navigation checks share existing computed intervals and cannot establish pass accuracy.
- PDF text limits apply after extraction. Concurrent path replacement by other processes and hard links outside the library to unindexed files require OS protections. No test material went to an external AI service. Answer quality remains unverified.
- Only the listed panels and local control calls run in the background. WASM and ordinary CLI execution remain synchronous. No end-to-end first-frame timing or STK measurement. External writes between checking and replacing, external replacements with identical metadata and crash recovery of temporary files remain unprotected.
- The XML subset accepts one unqualified OEM. There is no live XSD check. Comments and layout are lost on serialization. Numerical screens cannot guarantee reliable high-degree interpolation. The file picker supplies no interpolation policy. Use the command for an explicit choice. No comparison to a live STK instance, physical prediction error measurement or full CCSDS certification was performed.
- Both modes may miss narrow events or gaps between samples. Earth geometry omits terrain and light time. Invalidated results require manual recalculation. The demo uses zero EOP. Numerical agreement with STK remains unverified. Native sidebar selection and visibility still use names. IDs do not identify objects across separate projects or earlier copies.
- DE440 checks measure reader agreement for selected components of one ephemeris. Physical orbit uncertainty and equivalent external checks for satellite kernels remain unverified.

## [0.1.115] - 2026-12-19

### Changes

- Parameter self-description now covers every command: the other 40 commands declare their parameters too, so all 60 commands have a closed JSON Schema generated with schemars, and `Engine::execute` refuses unknown keys and non-object parameters for every command before it runs. `crates/engine/src/params.rs` gains 31 parameter structs, shared where commands take the same keys (for example `ObjectName` for `object.info`, `object.remove` and `object.delete`, `ObjectAtTime` for `satellite.state` and `object.subpoint`, `SiteSet` for `facility.set` and `target.set`, and `NoParams` for `scenario.info`, `scenario.demo`, `oem.reverify`, `edit.undo` and `edit.redo`).
- The key sets come from checking how each command actually reads its parameters: all 40 read fixed top-level keys only; none iterates the parameter object or hands it whole to another parser. Aliases (such as `latDeg`, `centralBody`, `displayFrame`, `ut1`, `xp`, `yp`, `step`, `tolerance`, `elevationMask`, `importScenario`, `durationMinutes` and `epochTai`) stay accepted and are marked `deprecated` in the schema; keys read only for certain values (such as the HPOP options of `propagator.set`, the field-of-view and boresight sub-keys of `sensor.set` and the access keys of `report.chart`) are declared too.
- `kernel.load`'s engine-internal marker `__preparedManualSpk` (the second step of a manual SPK load) is still accepted but kept out of the public schema with `#[schemars(skip)]`.
- Knowledge pack version 41: all 60 commands carry `paramSchema` with a filled `requiredParams`, and `knowledge.status` reports `describedCommands` 60.
- No production function's logic or trace changed: this version only adds parameter declarations and switches registrations from `None` to them; the 0.1.114 traces (`validate_params`, `Engine::param_schema`, `params::spec` and the others) cover the path.

### Migration

- Intended behaviour change: for these 40 commands, extra keys and non-object parameters are now refused instead of silently ignored. Every in-repository caller (UI, CLI, control channel, automation and tests) was checked and sends only keys the commands already read, except two tests, now corrected: the lenient example in `param_spec_tests` that sent `object.info` an extra `bogus` key is now a refusal example, and `command_effect_tests` sent `kernel.trajectory` the keys `start` and `stop`, which it never read (its keys are `startEt` and `stopEt`); it now sends `startEt`, `stopEt` and `stepSeconds`.
- The automation channel handles a manual SPK load with SHA-256 without going through `Engine::execute`, so extra keys on that path are not seen by the new check (unchanged behaviour).
- Knowledge pack version 41; the project file format is unchanged (schema 13). No new dependency.

### Validation

- `param_spec_tests` now covers all 60 commands: every command is described with a closed object schema, every required key is a property and every property has a description; the required keys of `object.info`, `report.chart` and `kernel.bind_gm`, zero properties for the five keyless commands, and `kernel.load`'s internal marker absent from its schema; null and `{}` give the same result and error class for all 60 commands; new alias and canonical-key calls (`object.create.target`, `target.set`, `facility.set`, `access.settings`, `eop.set`, `frame.set`, `object.state`, `propagate.track`, `object.visible`, `scenario.set`, `units.set`, `time.format`, `time.set`, `object.rename`, `edit.undo`, `edit.redo` and `body.set`) succeed on the sample scenario; unknown keys on `object.info`, `time.set`, `kernel.trajectory`, `edit.undo`, `units.set`, `report.chart`, `scenario.set` and `object.delete` are refused with the session unchanged and a message that names the key but not the value, and a refused chart writes no file; the knowledge pack reports `describedCommands` 60 with a schema on every catalog entry; the undescribed path is checked by calling `validate_params` directly.
- 6 mutation checks (script outside the repository, sources byte-identical after restore): `deny_unknown_fields` removed from `TimeSet`; `kernel.load`'s internal marker field removed (caught by the manual SPK load test); `object.info` back to undescribed; `eop.set`'s alias `ut1` removed; `time.set`'s `minutes` made optional; `access.compute`'s alias `start` removed. Each failed the tests.
- Whole-workspace `cargo test` passes 994 with 22 ignored under the new check, showing that no in-repository caller is refused.
- Complete local `cargo xtask ci` passes (Windows, Rust 1.99): fmt, `clippy -D warnings`, whole-workspace tests 994 passed and 22 ignored (external kernels or specific GPUs, not enabled), the mathlib gate, the knowledge pack (version 41, up to date), the WASM check (still with the existing `import_oem_path` unused warning from 0.1.106, not blocking), 54 bilingual documents, the layer check of 22 packages, assets and changelog. Under Rust 1.100.1, whole-workspace `clippy --all-targets -D warnings` reports 0 errors (only the 3 manifest warnings recorded in 0.1.112), and whole-workspace `cargo test` passes 994 with 22 ignored. GitHub CI runs on the pull request, which is the authority for its result.

### Limitations

- The schemas check key names only: types, ranges, nested shapes and relations such as "`body` or `parentBody`" are still checked by the commands, and the schema only documents them. Keys inside `scenario.set`'s `display` object are not checked for unknown names (unchanged). MCP still exposes 14 tools; the rmcp rewrite that exposes the other commands by effect is stage B. The manifest warnings and the traces for `OemEphemeris::uncovered` and the other functions listed in 0.1.112 are still open. STK oracle measurements were not run.

## [0.1.114] - 2026-12-19

### Changes

- Parameter self-description: commands can now declare their parameters. The new `crates/engine/src/params.rs` uses schemars (MIT) to generate a JSON Schema (draft 2020-12, inlined, `additionalProperties: false`) for each described command, with a description, unit and default per property; `CommandSpec` gains `params`. The first 20 described commands are the 14 MCP tools, `ai.status`, `ai.ask` and `standards.mount`, `standards.status`, `standards.search` and `standards.get`; the other 40 are not described yet. This is the second part of stage A of the AI/MCP plan: AI and MCP read parameters from the commands themselves instead of from a copy.
- Parameter check: `Engine::execute` checks a described command's parameters before the command runs and before any undo snapshot. An unknown key, or parameters that are neither an object nor null, return `invalid params`; the message names the key and never echoes a value, and the session is unchanged. Types, ranges and nested shapes are still checked by each command as before, so apart from unknown keys nothing accepted before is refused. Aliases (such as `latDeg`, `parentBody`, `start` and `rel_tol`) stay as their own parameters, marked `deprecated` in the schema; `required` lists the canonical keys only.
- New `Engine::param_schema(id)`. The knowledge pack's `CommandInfo` gains `paramSchema`, and `requiredParams` now comes from the schema's `required` (it was always empty before); `knowledge.status` gains `describedCommands`.
- MCP: `tools/list` in `stkcraft-cli mcp` now uses the engine's schemas, and the 14 hand-written schemas are removed. They no longer matched the commands: `access.compute`, for example, lacked `stepSeconds`, `toleranceSeconds` and the aliases, and `report.generate` lacked `windows`, `from`, `to` and `path`.
- DEBUG: new `engine::validate_params` (command namespace, whether described, parameter kind null/object/other and key count; `ok` or the error class `not_an_object` or `unknown_parameter`), `engine::Engine::param_schema` (namespace; property and required-key counts, or `not_described`), `engine::params::schema_of` (property and required-key counts) and `knowledge::CommandInfo::with_param_schema` (property count; required-key count, or `not_an_object`); `check_with` is traced through its boundary `validate_params`. The `engine::knowledge_commands` trace gains the described-command count. None records key names, values, ids or labels. Following the pull-request review, the changed `cmd_knowledge_status`, the new `params::spec`, `property_count` and `required_keys`, and the CLI's `mcp_tools` and `mcp_tools_call` have their own traces too: `engine::cmd_knowledge_status` (pack version, command and described counts, or the error class), `engine::params::spec` (the parameter struct's type name), `engine::params::property_count` and `engine::params::required_keys` (whether the key exists; the count), `cli::mcp_tools` (tool and described counts) and `cli::mcp_tools_call` (whether arguments were sent; the outcome `ok`, `invalid_request`, `unknown_tool` or `engine_error`), again without tool names, key names or values.

### Migration

- Intended behaviour change: for the 20 commands above, extra keys and non-object parameters are now refused instead of silently ignored. Every in-repository caller (UI, CLI, automation and tests) was checked and sends only keys the commands already read. The `kernel.state` diagnostics test used to send an extra `token` key to show secrets never reach the log; it is now two tests: the numeric trace as before, and the extra key refused with `secret` absent from the log.
- With `--debug-log`, every command execution writes one more DEBUG record, `engine::validate_params`.
- Knowledge pack version 40: described commands in `knowledge/commands/catalog.json` gain `paramSchema` and a filled `requiredParams`; both read as empty from older packs. The project file format is unchanged (schema 13).
- New dependencies schemars 1.2.3 and schemars_derive 1.2.3 (MIT), plus dyn-clone, ref-cast, ref-cast-impl and serde_derive_internals (MIT OR Apache-2.0), all on the licence allowlist; the engine now depends on serde directly.

### Validation

- 9 new engine tests (`param_spec_tests.rs`): exactly 20 commands are described, each schema is a closed object schema without `$schema`, `title` or `$defs`, every required key is a property and every property has a description; the required keys and alias markings of `access.compute`, `object.create.facility`, `object.create.satellite`, `report.generate`, `kernel.state`, `ai.ask` and `standards.get`; for all 20 commands null and `{}` give the same result and error class, and the check adds no error of its own; canonical keys and every alias form succeed on the sample scenario; unknown keys on 5 commands and 4 kinds of non-object parameters are refused with the session unchanged and a message that names the key but not the value, while undescribed commands stay lenient; the knowledge pack reports `describedCommands` 20 with correct `requiredParams` and `paramSchema`; the four new traces record success and failure without key names or values. Also 1 diagnostics test (the extra key is refused and never logged) and 1 CLI test (all 14 `tools/list` entries use the engine schemas, `access.compute` requires from and to, and an unknown key sent through MCP is refused without echoing its value).
- 7 mutation checks (script outside the repository, sources byte-identical after restore): `execute` skipping the check; non-objects treated as empty; `deny_unknown_fields` removed from `AccessCompute`; `kernel.state`'s `target` made optional; the check trace renamed; the knowledge pack not attaching schemas; `with_param_schema` accepting a non-object. Each failed the tests.
- Added after the pull-request review: 2 engine tests (the schema helpers and the declaration constructor trace only counts and the type name; the `knowledge.status` trace holds the version and counts) and 1 CLI unit test (the tool list and the four call outcomes are traced without tool names, key names or values). A second mutation check of 7 (each of the five new traces renamed; `unknown_tool` reported as `invalid_request`; `engine_error` reported as `ok`) each failed the tests, with sources identical after restore.
- Before the new tests were added, whole-workspace `cargo test` passed 981 (with the UI, automation, AI and CLI MCP tests running under the new check), showing that no in-repository caller is refused by it.
- Complete local `cargo xtask ci` passes (Windows, Rust 1.99): fmt, `clippy -D warnings`, whole-workspace tests 994 passed and 22 ignored (external kernels or specific GPUs, not enabled), the mathlib gate, the knowledge pack (version 40, up to date), the WASM check (schemars compiles for wasm32; still with the existing `import_oem_path` unused warning from 0.1.106, not blocking), 54 bilingual documents, the layer check of 22 packages, assets and changelog. Under Rust 1.100.1, whole-workspace `clippy --all-targets -D warnings` reports 0 errors (only the 3 manifest warnings recorded in 0.1.112), and whole-workspace `cargo test` passes 994 with 22 ignored. GitHub CI runs on the pull request, which is the authority for its result.

### Limitations

- The other 40 commands are not described yet and still ignore unknown keys; they follow in batches. The schemas check key names only: types, ranges, nested shapes and relations such as "`body` or `parentBody`" are still checked by the commands, and the schema only documents them. MCP is still the hand-written JSON-RPC server (protocol 2024-11-05); the rmcp rewrite is stage B. The manifest warnings and the traces for `OemEphemeris::uncovered` and the other functions listed in 0.1.112 are still open. STK oracle measurements were not run.

## [0.1.113] - 2026-12-18

### Changes

- Command effects: `CommandSpec` gains `effect` (`Effect::ReadOnly`, `Mutating`, `Destructive`, `External`), and all 60 commands declare one: 23 read-only, 26 mutating, 7 destructive and 4 external (`scenario.save`, `report.generate`, `report.chart`, `ai.ask`). This is the base of stage A of the AI/MCP plan: later, read-only commands may run automatically while every other command is gathered into a command plan that runs only after the user confirms it; the class comes only from the command's own declaration, and an undeclared command counts as mutating.
- Knowledge pack: the hand-kept `command_is_mutating` list in the engine is removed, and the catalog's read-only flag now comes from the declared effect. The old list called 10 commands read-only although they change the session, write a file or send data out: `scenario.demo`, `scenario.set`, `scenario.save`, `oem.reverify`, `satellite.set`, `object.visible`, `report.generate`, `report.chart`, `kernel.bind_gm` and `ai.ask`. The pack's `CommandInfo` and the skills' `SkillCommand` gain an `effect` field; knowledge pack version 39.
- One version line: GitHub `main` is the only product version line. New `cargo xtask version remote-check [<ref>]` (default `origin/main`) reads git objects only and requires the local version to equal the reference's or be exactly its next version, with the local changelog keeping every record of the reference; release candidates start at rc.1 and advance one number at a time (after rc.N only rc.N+1 or the final release); references that look like options or contain `:`, `..` or other characters are refused. The owner runs it before committing and before merging; it is not part of `xtask ci`. The versioning document gains a "GitHub is the single version line" section, names main's required check `gate / gate (ubuntu-24.04)`, and step 1 of the per-iteration procedure now fetches and branches from `origin/main`.
- The local repository was aligned with this rule (outside the repository; public history unaffected): local `main` points at GitHub `main` (0.1.112), 8 local branches equal to GitHub or already merged were deleted, the main working folder is on `main`, and the local solar-system line points at GitHub `archive/solar-system-overview`; every old reference is kept as a local backup reference.
- DEBUG: new `knowledge::CommandInfo::new`, `knowledge::CommandInfo::mutating`, `knowledge::CommandInfo::with_effect` (namespace or effect name; effect and read-only flag, never the command id or label) and `engine::knowledge_commands` (command count; count per effect), which is also the traced boundary for the const `Effect::as_str` and `Effect::is_read_only`. The knowledge package now depends on `stkcraft-trace`. Following the pull-request review, the changed `KnowledgePack::generate_with` and `Engine::new` have their own traces too: `knowledge::KnowledgePack::generate_with` (object, command, formula and document counts and the version; skill, command and read-only command counts, or the error class from the new `KnowledgeError::class`) and `engine::Engine::new` (command count and count per effect). Neither records ids, labels or paths.

### Migration

- Knowledge pack version 39: command entries in `knowledge/commands/catalog.json` and `knowledge/skills/*.json` gain `effect`; it reads as an empty string from older packs. The 10 commands above change `readOnly` from true to false. The project file format is unchanged (schema 13).

### Validation

- 6 new engine tests: command ids are unique and all four effects are used; the 10 commands above are not read-only, `ai.ask` is external and `object.delete` destructive; every read-only command, run on the sample scenario with no parameters and with representative ones, leaves the scenario, revision, time, hidden objects, undo/redo depth, kernel count and standards mount unchanged, with at least 16 successful calls; each command's `readOnly` and `effect` read back through `knowledge.skill` equal its declaration; the `engine::knowledge_commands` trace counts equal the commands per effect (`with_effect` records are capped at 16 per function, and with the `suppressed` count they add up to the command count); the `with_effect` trace is right for both the read-only and the confirmation outcome and holds no command id or label.
- 3 new xtask tests: `remote-check` accepts the same version, the next PATCH/MINOR/MAJOR, the next RC and an RC becoming final; it refuses a version behind, a skipped version, history missing or re-dating a remote record, and a remote changelog that does not match its manifest; it refuses references such as `--upload-pack=x`, `-n`, `main:Cargo.toml` and `main..HEAD` without running git. Run against `origin/main` it reports "same version" (0.1.112); with `-n` it fails.
- 4 mutation checks (script outside the repository, sources byte-identical after restore): `ai.ask` made read-only; `with_effect` always read-only; skills not copying `effect`; `is_read_only` always true. Each failed the tests.
- Added after the pull-request review: 2 engine tests (the `Engine::new` trace counts equal the commands per effect; a successful pack generation records 12 skills and the command and read-only command counts, while version 0 and a duplicate command id record only `invalid_version` and `duplicate_command`, with no id or label) and 1 xtask test (rc.1 to rc.2 is accepted; rc.1 to rc.100 and 0.1.112 to 0.2.0-rc.3 are refused). A second mutation check of 4 (generation trace renamed; error classes merged; candidate comparison changed to >=; `Engine::new` trace renamed) each failed the tests, with sources identical after restore.
- `cargo xtask layers` passes (22 packages; knowledge depending on trace is allowed) and `cargo xtask docs` passes (54 bilingual documents).
- Complete local `cargo xtask ci` passes (Windows, Rust 1.99): fmt, `clippy -D warnings`, whole-workspace tests 980 passed and 22 ignored (external kernels or specific GPUs, not enabled), the mathlib gate, the knowledge pack (version 39, up to date), the WASM check (still with the existing `import_oem_path` unused warning from 0.1.106, not blocking), bilingual documents, the layer check of 22 packages, assets and changelog. Under Rust 1.100.1, whole-workspace `clippy --all-targets -D warnings` reports 0 errors (only the 3 manifest warnings recorded in 0.1.112), and whole-workspace `cargo test` passes 980 with 22 ignored. GitHub CI runs on the pull request, which is the authority for its result.

### Limitations

- Parameter self-description (schemars `ParamSpec` and parameter validation in `Engine::execute`) moves to 0.1.114. The effect declarations are used only by the knowledge pack and tests so far; AI and MCP running or confirming commands by effect come in later stages. xtask is developer tooling and has no DEBUG traces. `remote-check` is not in the shared CI and must be run by hand. The manifest warnings and the traces for `OemEphemeris::uncovered` and the other functions listed in 0.1.112 are still open. STK oracle measurements were not run.

## [0.1.112] - 2026-12-18

### Changes

- CI fix: the first GitHub CI run of the public repository's main (0.1.111) failed at the shared gate's `cargo clippy --workspace --all-targets -D warnings` step. CI uses Rust 1.100 while the local default is 1.99; the newer clippy reports 5 errors in existing code that the older one does not.
- formats: the indexed double loops that write the OPM covariance lower triangle raised 4 `needless_range_loop` errors (KVN `ccsds::write_opm` and XML `ndm_xml::write_opm_xml`). The new `covariance_lower_triangle` yields (row, column, value) in the order CX_X to CVZ_VZ, and both writers use it; the written bytes are unchanged.
- ui-egui: once formats compiled, `save_recent_to` raised `needless_bool` (only for Windows targets, where the unix permission block is compiled out). It is split into an outer `save_recent_to` and an inner `write_recent_file` that returns the failing stage; behaviour is unchanged.
- render: on the pull request's Linux gate, 3 automation screenshot tests reported `resource unavailable: milkyway.jpg`. The texture is in the repository under `crates/render/assets/textures/`, but `load_texture` searched only 6 levels up for the checkout (a folder with `Cargo.toml`); Rust 1.100's cargo puts test binaries under `target/debug/build/<package>/<hash>/out/`, 7 levels below the checkout (8 with a separate `CARGO_TARGET_DIR`). The first main CI run stopped at clippy before the tests, so this had not shown. The search depth is now 10 (`CHECKOUT_SEARCH_DEPTH`, bounded like the file's two other loaders), and the candidate folders come from the new `texture_candidates`, each with a source class; the lookup order and the `STKCRAFT_ASSETS_DIR` override are unchanged. New `TextureError::class`.
- formats: following the pull-request review (the function diagnostics rule lets only const functions and logger internals rely on an enclosing trace), `covariance_lower_triangle` now builds a fixed array from a 21-entry (row, column) table, allocates nothing, and has its own trace.
- DEBUG: new `formats::ccsds::write_opm` (whether a covariance is present, the extra-field count; output bytes), `formats::ndm_xml::write_opm_xml` (whether a covariance is present; output bytes), `formats::ccsds::covariance_lower_triangle` (matrix rows; entry count, first and last (row, column), non-finite count, never values), `ui::save_recent_to` (project count; whether saved and entries written, or the failing stage `create_dir`, `serialize` or `write`), `ui::write_recent_file` (entry count; whether written or the failing stage), `render::texture_candidates` (whether an executable and working folder were given, the depth limit; candidate count and the checkout level) and `render::load_texture` (the texture name from the fixed list, whether the override is set; source class and image size in px, or the error class). None records text, object or project names, or paths.

### Migration

- None. Written OPM bytes, the recent-project file and the project file format are unchanged (schema 13).

### Validation

- Reproduced with a separately installed Rust 1.100.1 (the default toolchain is unchanged): before the fix `cargo +1.100.1 clippy --workspace --all-targets -D warnings` reported 4 errors in formats; with formats fixed it reported 1 in ui-egui; after both fixes it reports 0 errors and only 3 manifest warnings (the unused `anyhow` in xtask and the unused `authors` and `repository` in workspace.package), which do not fail the build.
- 4 new formats tests: one full 21-entry covariance round trip each in KVN and XML (distinct values, written in the order CX_X…CVZ_VZ, parsed back unchanged) and one trace test each (counts and bytes, no object name). 1 new ui-egui test: saving into a new folder succeeds (8 of 10 entries written), saving where a file blocks the parent folder fails with stage `create_dir`, and the trace holds no path or project name. These behaviour tests pass before and after the fix and show the output is unchanged; the fix itself is shown by the clippy result.
- Mutation check (script outside the repository, sources identical after restore): 5 in formats (the diagonal dropped from the iterator; row and column swapped; each trace renamed; XML value from the wrong cell) and 3 in ui-egui (trace renamed; stage name changed; outer function always true). Each failed the tests.
- Texture lookup reproduced: before the fix, 3 tests of `cargo +1.100.1 test -p stkcraft-automation --lib screenshot` failed with `milkyway.jpg` unavailable, the test binary sitting under `debug/build/stkcraft-automation/<hash>/out/`; after the fix all 8 pass. 2 new render tests: in a temporary checkout, the `target/debug/deps`, `target/debug/build/pkg/hash/out` and extra-target-level layouts all find the checkout's texture folder, 11 levels down finds none (the search is bounded), and the working folder gives two candidates; the trace records checkout level 7, the candidate count, source class and error class, and no path or invalid name. 1 new formats test: the iterator trace records 21 entries, first (0,0), last (5,5) and one NaN as one non-finite value, with no values. The ui-egui test also checks `ui::write_recent_file` for success and the `create_dir` failure.
- A second mutation check of 6 (search depth back to 6; checkout candidate removed; texture name recorded without the allow-list; iterator trace renamed; first reported as last; `write_recent_file` trace renamed, rerun in its multi-line form after fmt split the line) each failed the tests, with sources identical after restore.
- Complete local `cargo xtask ci` passes (Windows, Rust 1.99): fmt, `clippy -D warnings`, whole-workspace tests 968 passed and 22 ignored (external kernels or specific GPUs, not enabled), the mathlib gate (20 formulas, docs in sync), the knowledge pack (version 37, up to date), the WASM check (still with the existing `import_oem_path` unused warning from 0.1.106, not blocking), 54 bilingual documents, the layer check of 22 packages, assets and changelog. Under Rust 1.100.1, whole-workspace `clippy --all-targets -D warnings` reports 0 errors (the first rerun flagged `unwrap_used` in the new test helpers, cleared by the test-module allow already used in render), and whole-workspace `cargo test` passes 968 with 22 ignored. GitHub CI runs on the pull request, which is the authority for its result. STK oracle measurements were not run.

### Limitations

- The manifest warnings are not handled. CI uses an unpinned stable toolchain, so a later clippy release can report new errors. `OemEphemeris::uncovered`, `engine::oem_utc_text`, `render::wrap_note` and `label_char_width`, already on main from 0.1.108–0.1.110, still rely on enclosing traces; a separate pull request adds their contracts. `load_user_galaxy` in `universe/gpu.rs` still searches 6 levels; it reads an optional, untracked user resource and is unchanged. STK oracle measurements were not run.

## [0.1.111] - 2026-12-18

### Changes

- Version-history clarification and publishing rules, in preparation for the first push to the public repository `spacelibres/STKCraft`. The owner chose this line (0.1.110) as main; its history is not renumbered.
- The records 0.1.56–0.1.90 made on the parallel line `codex/solar-system-overview` from 2026-12-12 to 2026-12-13 are not the same versions as the records with those numbers here: the two lines forked around 0.1.70, and records with the same number differ in content and date. That line is kept in the public repository as the read-only archive branch `archive/solar-system-overview` and never advances the version; its UI and packaging features are merged into main later one by one through pull requests, each with a new PATCH version.
- Before the first publication the personal author address is rewritten to a GitHub noreply address, which changes every commit id. Commit ids cited in earlier records here ("source commit", the documentation-branch integration and so on) refer to the commits before the rewrite and cannot be found in the public repository; SHA-256 file hashes are unaffected.
- Documentation: `docs/versioning-and-changelog.md` and its English mirror gain the sections "Parallel lines and duplicate versions" and "Public repository and authorship": one main line advances the version and parallel work takes a version when merged; duplicate versions are explained by a record, never rewritten; archive lines are named `archive/<name>`; main is protected and changes only through pull requests; public commits use a noreply address; internal versions get no tag. The status line and revision history are updated.

### Migration

- Application code and the project file format are unchanged (schema 13). Local old branches have different commit ids from the public repository; continue from `origin/main` or the archive branch, and do not push old branches directly.

### Validation

- Read-only checks: the fork point of the two lines; the 35 duplicated versions 0.1.56–0.1.90 differ in date and content; 7 lines in each language of this changelog cite commit ids.
- Complete local `cargo xtask ci` passes (Windows): fmt, `clippy -D warnings`, whole-workspace tests 960 passed and 22 ignored (external kernels or specific GPUs, not enabled), the mathlib gate (20 formulas, docs in sync), the knowledge pack (the docs index changed, now version 37, up to date), the WASM check (still with the existing `import_oem_path` unused warning from 0.1.106, not blocking), 54 bilingual documents, the layer check of 22 packages, assets and changelog. STK oracle measurements were not run.

### Limitations

- The parallel line's UI and packaging features are not yet merged into main. Duplicate versions are only explained; `cargo xtask changelog --check` does not check for duplicates across branches. STK oracle measurements were not run.

## [0.1.110] - 2026-12-18

### Changes

- UI fix, following 0.1.109: in PNG export (the ICRF 2D orbit view and the Earth map), notes were written as labels at a fixed 13 px line pitch while the `draw_label` backing is 20 px tall, so neighbouring notes covered each other. Each label was also cut at 64 characters without wrapping, so a long OEM gap error lost both gap ends and could run off a narrow image.
- render: new `note_labels`. Notes wrap at spaces to the image width less 16 px (hard-breaking a word that is too long), each line has at most 64 characters (`LABEL_MAX_CHARS`, which `draw_label` now uses too), and lines are stacked 22 px apart (`NOTE_LINE_PITCH`, the 20 px backing plus a 2 px gap) from a first baseline at 24 px. A line whose backing would pass the image bottom, and every line after it, is not drawn. The note caps are unchanged (5 in the orbit view, 4 on the map), as are the note text and colour. The `draw_label` backing is unchanged.
- ui-egui: both export paths in `report.rs` use `note_labels`.
- DEBUG: `render::note_labels` records the note count, image width and height (px) and the cap, and outputs the notes drawn whole, the line count, the notes dropped and whether drawing stopped at the bottom. It never records note text, which can name objects. The inner `wrap_note` runs only inside that boundary.
- The UI-parity gap rows are for maintainers to update in their batch.

### Migration

- None. The project file format is unchanged (schema 13). Notes in exported PNGs now wrap and no longer overlap.

### Validation

- 2 new render tests:
  - On a 640 px wide image, the roughly 190-character gap note becomes at least 3 lines. Each line fits the width and has at most 64 characters, and the lines join back to the original text, so both gap ends are kept.
  - Neighbouring lines are at least 21 px apart, so the backings do not overlap, and the first backing stays inside the top.
  - At 2000 px wide every line still has at most 64 characters.
  - Of 6 notes, 4 are drawn.
  - On a 60 px tall image only part is drawn and nothing passes the bottom.
  - After rasterising, rows 27–28 between the first two backings stay the background colour.
  - The trace records the counts and whether drawing stopped, and no note text.
- The 21 existing ui-egui export tests still pass.
- Mutation check (6 mutations, script outside the repository, sources identical after restore): no wrapping; line pitch back to 13 px; the bottom bound removed; the 64-character cap removed; the note cap ignored; the trace renamed. Each failed the tests.
- App check (release build, driven over the control channel, no clicks):
  - A two-segment OEM was imported and the time set to minute 70.
  - `ui.screenshot` was refused by the existing automation policy "mars has no compatible state with kernel parent sun". That refusal has been there since 0.1.107 and is unrelated to this change, and that path does not go through `report.rs`.
  - The UI export can only be started from the menu and a file dialog, which needs clicks, so it was not checked in the app.
  - The app was stopped by its PID and wrote no new error log.
- `cargo clippy -p stkcraft-render -p stkcraft-ui-egui --all-targets -D warnings` is clean.
- Complete local `cargo xtask ci` passes (Windows): fmt, `clippy -D warnings`, whole-workspace tests 960 passed and 22 ignored (external kernels or specific GPUs, not enabled), the mathlib gate (20 formulas, docs in sync), the knowledge pack (version 36, up to date), the WASM check (still with the existing `import_oem_path` unused warning from 0.1.106, not blocking), 54 bilingual documents, the layer check of 22 packages, assets and changelog. STK oracle measurements were not run.

### Limitations

- Notes in the UI PNG export were not inspected in the running app; they are covered by the render unit tests and the raster check. The built-in PNG label glyphs cover ASCII only, and other characters still render as boxes (an existing limitation). STK oracle measurements were not run.

## [0.1.109] - 2026-12-18

### Changes

- UI fix: in the 0.1.108 app check, the Earth 2D map showed three notes at an OEM gap time. The third note, the gap error, was drawn at a fixed 15 px line pitch over the top edge of the map image, where its orange text sat on the white polar clouds and could not be read.
- ui-egui: new `paint_map_notes` (`MAP_NOTE_LIMIT` = 4, the same cap as before). Each note wraps to the canvas width, as in the 3D view, is drawn on a translucent canvas-coloured backing (`theme::Tokens::canvas`), and is stacked by its measured height. A note that would pass the canvas bottom, and every note after it, is not drawn. Note text and colour are unchanged.
- DEBUG: `ui::paint_map_notes` records the note count, canvas width and height (px) and the cap, and outputs the drawn and dropped counts and the stacked height (px). It never records note text, which can name objects.
- The UI-parity gap rows are for maintainers to update in their batch.

### Migration

- None. The project file format is unchanged (schema 13). Map notes now have a backing, and long notes wrap.

### Validation

- New ui-egui test:
  - On a 400×300 canvas, 4 of 6 notes are drawn. Their backings lie inside the canvas and do not overlap.
  - The long gap note wraps (taller than 1.5 lines).
  - Each note has exactly one backing and one text shape.
  - On a 60 px canvas only 1–2 notes are drawn and none passes the bottom.
  - The trace records the counts and no note text.
- Mutation check (6 mutations, script outside the repository, sources identical after restore): backing removed; no wrapping; no stacking by height; the 4-note cap removed; the bottom bound removed; the trace renamed. Each failed the test. The map call site itself is not unit-tested; the app check covers it.
- App check (release build, driven over the control channel, no clicks, window-only capture):
  - A two-segment OEM was imported and the time set to minute 70.
  - All three notes sit on dark backing, the gap error is fully readable, and it no longer blends into the map.
  - The error log has 5 lines, all for the refused requests, and no panic.
  - The app was stopped by its PID.
- `cargo clippy -p stkcraft-ui-egui --all-targets -D warnings` is clean.
- Complete local `cargo xtask ci` passes (Windows): fmt, `clippy -D warnings`, whole-workspace tests 958 passed and 22 ignored (external kernels or specific GPUs, not enabled), the mathlib gate (20 formulas, docs in sync), the knowledge pack (version 36, up to date), the WASM check (still with the existing `import_oem_path` unused warning from 0.1.106, not blocking), 54 bilingual documents, the layer check of 22 packages, assets and changelog. STK oracle measurements were not run.

### Limitations

- Notes in the PNG export are still written as labels at a fixed line pitch without a backing; this iteration does not change them. STK oracle measurements were not run.

## [0.1.108] - 2026-12-18

### Changes

- Plan stage P1b/P3 (scientific exchange), a fix to the CCSDS OEM ephemeris import. In the app check, a time inside an OEM's overall coverage but in a gap between two segments was reported as `outside OEM coverage`, naming the whole window, which contradicted the time being inside it. The gap is now reported on its own, with both of its ends.
- formats: `OemErrorKind` gains `CoverageGap { previous_stop, next_start }`, class `coverage_gap`, with `segment` set to the segment after the gap. A time before the first segment or after the last is still `outside_coverage`. Nothing is interpolated across segments.
- engine: in a gap, an OEM satellite's states, reports and access return "<satellite>: no OEM data between segments from <UTC> to <UTC> (OEM coverage <start> to <stop>)"; the `outside OEM coverage` text outside the coverage is unchanged.
- DEBUG: in a gap, the `formats::oem::OemEphemeris::state_at` trace records class `coverage_gap` and the segment. The new functions `OemEphemeris::uncovered` and `engine::oem_utc_text` run only inside the traced `formats::oem::OemEphemeris::state_at` and `engine::oem_state` boundaries. No paths or names are recorded.
- Documentation: `docs/coordinate-systems.md`, `docs/control-protocol.md` and their English mirrors describe the gap error. Gap row FF3 is for maintainers to update in their batch.

### Migration

- Code that matches exhaustively on `OemErrorKind` needs a `CoverageGap` arm. The error text for a time in a gap changes from `outside OEM coverage` to `no OEM data between segments`. The project file format is unchanged (schema 13).

### Validation

- New formats test: between two segments (0–60 s and 80–120 s), 1 ns after 60 s, 70 s and 1 ns before 80 s return `coverage_gap` with segment 1 and gap ends 60 s and 80 s; both segment endpoints still have states; before the first and after the last segment is still `outside_coverage`; the trace records the class and segment. New engine test: a two-segment OEM (0–30 min and 40–60 min) is imported; a state in the gap (including 1 s from each end) gives an error naming both ends in UTC and not `outside OEM coverage`; after the coverage it is still `outside OEM coverage`; a report across the gap returns the gap error.
- Mutation check (6 mutations, script outside the repository, sources identical after restore): the gap never detected; the earlier segment reported; the gap ends swapped; the engine falling back to the old text; the class renamed. Each of these five failed at least one test. The sixth, removing the `epoch < after.useable_start` guard, still passes: `state_at` calls `uncovered` only when no useable span holds the time, so the segment after the last one stopping before the request must start after it and the guard can never be false. It is an equivalent mutant, and the guard is kept as a defence.
- `cargo clippy -p stkcraft-formats -p stkcraft-engine --all-targets -D warnings` is clean.
- Complete local `cargo xtask ci` passes (Windows): fmt, `clippy -D warnings`, whole-workspace tests 957 passed and 22 ignored (external kernels or specific GPUs, not enabled), the mathlib gate (20 formulas, docs in sync), the knowledge pack (version 36, up to date), WASM, 54 bilingual documents, the layer check of 22 packages, assets and changelog. STK oracle measurements were not run.

### Limitations

- Nothing is interpolated in a gap and no state is given there. The fix has not been rechecked in the app. Accuracy is `unverified`; STK oracle measurements were not run.

## [0.1.107] - 2026-12-17

### Changes

- Plan stage P1b/P3 (scientific exchange), fifth step of the owner-chosen CCSDS OEM ephemeris import: OEM satellites get ground tracks and 3D orbit paths. Owner decision: draw the satellite's whole OEM coverage within the scenario span, with up to about 2,000 evenly spaced samples (finer for short files), breaking the line where there is no data, drawing nothing outside the coverage, and keeping the track fixed while time animates.
- render: new `oem_track_minutes`: the sample times are the intersection of the useable coverage and the scenario span, evenly spaced, at least 10 s apart (`MIN_OEM_TRACK_STEP_SECONDS`), at most 2,001 (`MAX_OEM_TRACK_SAMPLES`), both ends included; error classes `invalid_coverage`, `no_overlap` and `time_range`. The 2D map draws the OEM ground track at these times and breaks the line where a sample fails (instead of dropping the whole track as the period path does); dateline splitting moves into a shared `push_track_lines` (TLE and element satellites are unchanged). The 3D view draws the path at the same times, each point the state minus the host position at that time plus the current host position, one `Path3d` per run of data, still within the 128-path cap. Notes are shown for gaps, for a track with no state at all, and for coverage outside the scenario span. The 0.1.106 "not available yet" notes are gone.
- DEBUG: `render::oem_track_minutes` records the coverage and scenario span (TAI seconds) and the sample count with the first and last minute, or the error class; no paths or names.
- Documentation: `docs/coordinate-systems.md`, `docs/control-protocol.md` and their English mirrors describe the OEM track rules. Gap row FF3 advances further, for maintainers to update in their batch.

### Migration

- None. The project file format is unchanged (schema 13). Opening a scenario with OEM satellites now draws their tracks over the coverage.

### Validation

- 4 new render tests: sample times (361 at 10 s for one hour; clipped to the scenario start and stop; 2,001 for ten days; no overlap and reversed coverage refused by class); the trace records the sample count and error class and no path; in 2D a gap in the middle gives two lines and a note, and no state at all gives no line and a note; in 3D, with a host that moves over time, two paths whose first and last points equal the state minus the host then plus the host now, and a gaps note. The 0.1.106 2D and 3D OEM tests still pass (coverage outside the scenario span: a note and no track). `stkcraft-render` 91 unit tests pass; the engine, ui-egui and automation tests pass.
- Mutation check (9 mutations, script outside the repository, sources identical after restore): a 2D gap does not break the line; no clipping to the scenario start; the 10 s floor removed; the sample cap off by two; the 2D gaps note dropped; the trace renamed; the 3D host composition dropped; the 3D path not split at a gap; the 3D gaps note dropped. Each failed at least one test.
- Workspace `cargo clippy --all-targets -D warnings` is clean.
- Complete local `cargo xtask ci` passes (Windows): fmt, `clippy -D warnings`, whole-workspace tests 955 passed and 22 ignored (external kernels or specific GPUs, not enabled), the mathlib gate (20 formulas, docs in sync), the knowledge pack (version 36, up to date), WASM, 54 bilingual documents, the layer check of 22 packages, assets and changelog. STK oracle measurements were not run.

### Limitations

- There is no end-to-end test from an engine OEM import to the map; track drawing is tested at the render resolver level.
- Each OEM track evaluates up to 2,001 states every time a scene is built; UI performance with long ephemerides is unmeasured. CLI `convert --to stkcraft`, OEM export, OEM covariance, TEME and Earth-fixed OEMs, and sensors on OEM satellites are still not implemented. Accuracy is `unverified`; STK oracle measurements were not run.

## [0.1.106] - 2026-12-17

### Changes

- Plan stage P1b/P3 (scientific exchange), fourth step of the owner-chosen CCSDS OEM ephemeris import: a satellite can use an imported OEM file as its orbit source. Owner decisions: the project file references the OEM file and pins its SHA-256 (no content is embedded); this iteration delivers the core, and coverage-aware track drawing comes next; reports and access whose interval leaves the coverage are refused; an import only adds one satellite to the open scenario and leaves its time span alone.
- New command `object.import.oem` (menu "Scenario ▸ Import OEM Ephemeris"): `path`, optional `name` (default OBJECT_NAME, with `-2` and so on appended when taken) and optional `sha256`. The file is read read-only, at most 8 MiB, must be UTF-8, and must pass `formats::ccsds::parse_oem` and the 0.1.105 `formats::oem::oem_ephemeris` computability checks; the satellite is added with the OEM center as its body. The reply gives the SHA-256, `integrity: content-matched`, center, time system, each segment's method and points, the coverage (TAI and UTC) and warnings (unused accelerations, coverage that misses the scenario span). The menu and palette first open a file picker (the web build says it is not available yet); programmatic calls never open a dialog. New command `oem.reverify` reads and checks every OEM file the scenario references again.
- scenario: new `OrbitSource::Oem(OemSource)`. `OemSource` records only the canonical path, the lowercase hexadecimal SHA-256, the source kind `user-supplied`, the useable coverage (TAI) and the segment count, and has `validate()`; new `add_satellite_oem`; a scenario references at most 16 distinct OEM files. The scenario itself never reads files and refuses OEM satellite states (they need the engine's verified OEM service) instead of substituting other data. Project files move to schema 13: schemas 12 and 11 are migrated on load (neither may contain an `oem` orbit source) and saving always writes 13.
- engine: a session cache of verified ephemerides keyed by SHA-256. Opening a project (`scenario.load`) reads each OEM file once and checks its hash and recorded coverage; when a file is missing or changed the satellite stays in the scenario but its states, reports and access return `OEM file unavailable` with the reason, and no other model is used. An OEM satellite's ICRF state is the center's host state plus the interpolated relative state; in other geocentric frames (Earth center only) the position is rotated from ICRF and the velocity is R·v plus the frame-rotation term (the frame is evaluated at ±0.5 s, the OEM never outside its coverage, so states hold up to the coverage bounds). States outside the coverage, and reports or access whose interval leaves it, return an `outside OEM coverage` error naming the window in UTC. OEM satellites have no orbit period; sensors on OEM satellites are not supported yet. In `object.info`, `orbitType` is `oem` and the `oem` field gives only the file name, SHA-256, segment count and coverage.
- render: the 2D map and the 3D view place OEM satellites, but ground tracks and orbit paths are not drawn yet; a "not available yet" note is shown and no track is fabricated.
- Knowledge pack: the Satellite object's orbit representations include `orbit.oem`; `object.import.oem` is a mutating command, and it and `oem.reverify` apply to Satellite.
- DEBUG: `engine::read_oem_file` (whether a hash was expected; byte count, first 12 hash digits, segment and data-line counts and time system, or the failing stage), `engine::verify_oem_sources` (OEM satellite count; verified and unavailable file counts), `engine::oem_state` (frame, minutes, TAI, owner NAIF id; the state in km and km/s or an error class), `scenario::OemSource::validate` (segment count, path length, hash prefix; coverage length or the failing field), `scenario::Scenario::add_satellite_oem` (owner NAIF id, segment and satellite counts; whether it was added); `scenario::load_schema` gains the class `migrated_from_12` and `engine::interactive_orbit_periods` gains `excluded_oem`. None records paths, object names or file content.
- Documentation: `docs/control-protocol.md` and its English mirror describe schema 13 and the two new commands. Gap row FF3 (CCSDS OEM read/write) advances further (the import path works; OEM export and covariance are still missing), for maintainers to update in their batch.

### Migration

- Project files are saved as schema 13, which older versions of the program cannot open; schema 12 and 11 files open and become schema 13 on the next save.
- A project with OEM satellites references external OEM files: moving or changing such a file makes the satellite unavailable; restore the original file and run `oem.reverify`.
- The new `OrbitSource::Oem` variant requires a new arm in library code that matches `OrbitSource` exhaustively (all such code in the repository is updated).

### Validation

- New tests: scenario 3 (a schema 13 round trip in which the scenario never evaluates an OEM state, and OEM refused in schema 11 and 12; nine invalid identities and the 16-file limit, with the scenario unchanged by refusals; traces without paths or names), and the schema migration test now migrates 11 and 12 and refuses 10 and 14; engine 6 (after import the ICRF state equals the `formats` interpolation within 1e-9 km, the ITRF velocity matches a central difference and holds at the coverage bounds, states outside the coverage and `satellite.state` are refused, `object.info` gives only the file name, a taken name gets a suffix, undo; 12 refusals leaving the scenario and undo stack unchanged; save and reopen, unavailable after the file changes, available again after `oem.reverify` once restored, unavailable after deletion, refused in an unverified session; reports and access refused outside and computed inside the coverage; a Moon-centred OEM equals the Moon host state plus the relative state and refuses non-ICRF frames, and sensors on OEM satellites are refused; traces without paths or names); render 2 (2D and 3D place the satellite and show a note without drawing a track); ui-egui 1 (the status line after choosing a file, for success and failure). Earlier scenario, engine, automation and CLI tests that asserted schema 12 now assert 13.
- Mutation check (17 mutations, script outside the repository, sources identical after restore): the scenario evaluates OEM states itself; uppercase hashes accepted; OEM accepted in schema 11/12; the 16-file limit off by one; schema 12 traced as current; host state not added; expected hash not compared; the coverage error loses its window; no verification on open; frame-rotation term dropped; import not undoable; sensors on OEM satellites allowed; the default name always suffixed; a trace renamed; the OEM branch skipped; the 2D note dropped; the 3D note dropped. Each failed at least one test (three multi-line patterns missed because of CRLF and were rerun with single-line patterns, then caught).
- Workspace `cargo clippy --all-targets -D warnings` is clean.
- Complete local `cargo xtask ci` passes (Windows): fmt, `clippy -D warnings`, whole-workspace tests 951 passed and 22 ignored (external kernels or specific GPUs, not enabled), the mathlib gate (20 formulas, docs in sync), the regenerated knowledge pack (version 36), WASM, 54 bilingual documents, the layer check of 22 packages, assets and changelog. The first run failed at clippy (the new UI test module was registered under `cfg(all(test, not(wasm32)))`, so `unwrap()` in its helper was not treated as test code); registered under `cfg(test)`, the rerun passed. STK oracle measurements were not run.

### Limitations

- Coverage-aware OEM ground tracks and 3D paths, CLI `convert --to stkcraft` for OEM, OEM export, OEM covariance, TEME and Earth-fixed OEMs, and sensors on OEM satellites are not implemented.
- Opening a project reads OEM files (up to 8 MiB each) synchronously under the engine lock. The interpolation is checked only against closed forms, not an external oracle, so its accuracy is `unverified`; STK oracle measurements were not run.

## [0.1.105] - 2026-12-17

### Changes

- Plan stage P1b/P3 (scientific exchange), third step of the owner-chosen CCSDS OEM ephemeris import: new `formats::oem` checks whether a parsed OEM (ODM 502.0-B-3) can be computed with and evaluates it inside its coverage. `oem_ephemeris` places the message on the internal TAI timeline in ICRF km and km/s; `OemEphemeris::state_at` returns the interpolated state, center body, segment and window. Until now an OEM was only parsed for syntax, with raw-string epochs and no numerical use.
- Computability rules, each with a stable error class:
  - one time system for the whole message (UTC, TAI, TT, GPS or TDB, converted through `formats::timecode`) and one object;
  - epochs strictly increase within a segment and lie in START/STOP;
  - the useable span is USEABLE_START/STOP_TIME, or the first and last data lines when absent, and must lie within the data lines; consecutive useable spans may share only an endpoint;
  - REF_FRAME ICRF and GCRF (used as ICRF axes) and EME2000/J2000 (positions and velocities rotated by the constant `stkcraft-frames` frame bias); other frames are refused for now;
  - CENTER_NAME must be a body of the `stkcraft-ephem` hierarchy;
  - INTERPOLATION and its degree are required (owner decision: no default method; a missing one is `missing_interpolation`). LAGRANGE degree d uses d+1 points, at most 64; HERMITE degree d ≥ 2 uses floor((d+2)/2) position-and-velocity nodes, at most 32; LINEAR needs degree 1; too few data lines are refused.
- Evaluation uses only the segment whose useable span holds the request, takes the later segment at a shared endpoint, never mixes data lines of different segments, and returns `outside_coverage` outside every useable span instead of extrapolating. Windows and interpolation reuse the 0.1.104 `mathlib::num::centred_window`, `lagrange` and `hermite_with_derivative`; data lines outside the useable span but inside the data may feed the window.
- Parser (`formats::ccsds`):
  - `OemSegment` gains `useable_start_time` and `useable_stop_time`, no longer kept in `extra`;
  - it gains `accelerations` and accepts 10-field data lines with accelerations (owner decision: stored and written back, not used for interpolation yet); 7- and 10-field lines may be mixed, and any other field count is still refused;
  - covariance blocks are now refused as `Unsupported("OEM covariance")` instead of a misleading data-line error;
  - `FormatError` gains `class()` and `line()`.
- `stkcraft-formats` (L3) now depends on `stkcraft-mathlib`, `stkcraft-frames` and `stkcraft-ephem` (all L0). The mathlib registry adds `crate:stkcraft-formats` to used_by of `num.interp.lagrange` and `num.interp.hermite`.
- DEBUG:
  - `formats::ccsds::parse_oem` records the byte count and the segment, data-line and acceleration counts, or the error class and line;
  - `formats::ccsds::write_oem` records the counts and output bytes;
  - `formats::oem::oem_ephemeris` records the time system and, for up to 16 segments, the center, frame, method, degree, points and useable span (TAI), or the error class, segment, line index and keyword;
  - `formats::oem::OemEphemeris::state_at` records the TAI epoch, segment, center, window start and size, and the position (km) and velocity (km/s) norms, or the error class.
  - None of them records object names or raw text.
- Documentation: a new "CCSDS OEM evaluation" section in `docs/coordinate-systems.md` and its English mirror; used_by updated in `docs/mathlib.md` and its mirror. Gap row FF3 (CCSDS OEM read/write) is partly addressed, for maintainers to update in their batch.
- No command or scenario uses `formats::oem` yet.

### Migration

- `OemSegment` has three new public fields (`useable_start_time`, `useable_stop_time`, `accelerations`); code that builds it directly must add them (only `formats` itself does so in this repository).
- USEABLE times in an OEM are now read as fields and written after STOP_TIME rather than kept as unknown fields.
- OEMs with accelerations, which failed to parse before, are now read. The project file format is unchanged.

### Validation

- 9 new `formats` tests:
  - LAGRANGE degree 3 and HERMITE degree 3 reproduce a cubic and its derivative on unequal epochs (1e-8 km in position, 1e-10 km/s in velocity), including the shifted windows at both ends;
  - for a circular two-body orbit sampled every 60 s, LAGRANGE and HERMITE degree 7 match the closed form within 1e-6 km and 1e-9 km/s;
  - LINEAR gives the midpoint;
  - EME2000 and J2000 equal the ICRF result times the frame bias and move the position by more than 0.1 m; GCRF equals ICRF;
  - in a two-segment message the later segment owns the shared endpoint, one nanosecond either side uses its own segment, and outside coverage is `outside_coverage`;
  - with a narrower useable span the boundary is evaluated, one nanosecond outside is refused and the window uses data lines outside the useable span; without USEABLE, times before the first data line are refused;
  - 25 uncomputable messages are refused by class (including MET, 23:59:60 after the leap-second freeze, repeated and out-of-order epochs, mixed time systems and objects, overlapping useable spans and no segments);
  - parser: USEABLE times and accelerations round-trip, 8- and 11-field lines are refused with their line number, and covariance is `unsupported`;
  - trace tests check the records and that object names, object ids and raw time codes are absent.
- Mutation check (15 mutations, script outside the repository, sources identical after restore): epoch order unchecked; coverage ignored (extrapolation); Hermite node count off by one; frame bias on the wrong frame; time systems not compared; useable span defaulting to START; data-line count unchecked; earlier segment at a shared endpoint; trace renamed; Lagrange using d+2 points; useable overlap unchecked; STOP unchecked; mixed objects accepted; accelerations dropped on write; covariance read as data. Each failed at least one test.
- `stkcraft-formats` 55 unit tests pass; `cargo clippy -p stkcraft-formats -p stkcraft-mathlib --all-targets -D warnings` is clean.
- Complete local `cargo xtask ci` passes (Windows): fmt, `clippy -D warnings`, whole-workspace tests 939 passed and 22 ignored (external kernels or specific GPUs, not enabled), the mathlib gate (20 formulas, docs in sync), the knowledge pack (version 35, up to date), WASM, 54 bilingual documents, the layer check of 22 packages (including the three new L0 dependencies of formats), assets and changelog. STK oracle measurements were not run.

### Limitations

- No command imports an OEM and no scenario can use one as an orbit source yet; that is the next iteration (scenario schema 13, engine, render, ui).
- TEME, TOD, MOD and Earth-fixed OEMs need velocity transport in `frames` and are refused for now; OEM covariance and OEM in NDM/XML are not implemented; accelerations are not used for interpolation.
- Accuracy is checked only against closed forms, not an external oracle, and is labelled `unverified`.

## [0.1.104] - 2026-12-17

### Changes

- Plan stage P1b/P3 (scientific exchange): a product defect found while preparing the OEM ephemeris import is fixed. `ephem::spice` read SPK types 9 and 13 in an invented layout (the first three words as mid/radius/n, 7-word records, a fixed 5-point Lagrange for type 9 and a two-point Hermite for type 13), so real kernels were refused or misread. It now reads the layout of the NAIF SPK Required Reading: N states, N epochs, a directory of every 100th epoch, the degree or the window size minus one, then N. A segment must hold exactly 7N + floor((N - 1) / 100) + 2 words with finite, strictly increasing epochs; a request outside the first and last epochs is `OutOfRange` and is never extrapolated.
- Shared interpolation moves into mathlib (`stkcraft-ephem` now depends on `stkcraft-mathlib`; both are L0): `num::centred_window` chooses the window by the NAIF rule (an even count brackets the request, an odd count centres on the nearest node and takes the earlier one on a tie, and the window shifts at the ends without changing size); `num::lagrange` interpolates at any degree; `num::hermite_with_derivative` gives the Hermite value and derivative from divided differences on doubled nodes, and the two-point `hermite` now calls it. The point cap is `MAX_INTERPOLATION_POINTS = 64`, with at most 32 Hermite nodes. Registry: `num.interp.hermite` points to the new implementation (Burden & Faires 2011 §3.4, used_by `crate:stkcraft-ephem` and `command:kernel.state`), and `num.interp.lagrange` is new (Burden & Faires 2011 §3.1); 19 → 20 formulas.
- Type 9 interpolates all six components with Lagrange; type 13 fits each position component and its velocity with Hermite and takes the velocity as the derivative. This reader accepts at most 64 type 9 points and a type 13 window of at most 32. These are STKCraft's hostile-input bounds, not NAIF limits.
- DEBUG: `mathlib::num::centred_window`, `mathlib::num::lagrange` and `mathlib::num::hermite_with_derivative` record the point count and request time, and the window start or result, or an error class (`bad_count`, `bad_times`, `outside_nodes`, `too_many_nodes`, `non_finite`, `non_finite_result`); `ephem::spice::evaluate_states` records the data type, target, center, TDB seconds and segment words, and the state, window size and start, or an error class (`out_of_range`, `malformed`, `other`).
- The synthetic type 9 kernel fixtures in the tests are rewritten to the NAIF layout (N = 2, degree 1, 16 words) in the engine, automation, ui-egui and CLI tests; file offsets and pinned SHA-256 values change with them, and the expected values do not.
- Documentation: a new "SPK types 9 and 13" section in `docs/coordinate-systems.md` and its English mirror; the `docs/mathlib.md` catalog and its mirror list 20 formulas.

### Migration

- Type 9/13 files written in the invented pre-0.1.104 layout are now refused; real kernels in the NAIF layout are now read. The synthetic fixtures in the repository are rewritten and their pinned hashes change (for example `a3f1fc47…` → `2989b5bc…` and `1255100c…` → `991d6374…`). The project file format is unchanged.

### Validation

- New mathlib tests: the cubic Hermite closed form; Lagrange reproduces polynomials and matches the nodal-product error; a quintic Hermite and its derivative; the window rules; hostile input; traces. `stkcraft-mathlib` 53 unit tests and the catalog and gate tests pass (docs in sync).
- New ephem tests: type 9 reproduces a cubic on unequal epochs; the window is centred and shifted at the ends; type 13 uses positions and velocities in its window; an N = 250 segment with an epoch directory is read in place; malformed segments are refused by class; a trace test checks the type, window and error class. Five of them failed on the old reader and pass now. `stkcraft-ephem` 68 passed, 8 ignored.
- Mutation check (11 mutations, restored with nothing left in the source): even and odd rules swapped; no shift at the ends; the farther node taken; Lagrange sign; Hermite derivative nodes; N and the control word swapped; directory ignored; type 13 velocity interpolated separately; no `OutOfRange`; the trace renamed (caught once the ephem trace test was added). Each failed at least one test. "Epoch order unchecked" survived as an equivalent mutant: mathlib `centred_window` refuses the same inputs as `bad_times`.
- Workspace `cargo clippy --all-targets -D warnings` is clean.
- Complete local `cargo xtask ci` passes (Windows): fmt, `clippy -D warnings`, whole-workspace tests 928 passed and 22 ignored (external kernels or specific GPUs, not enabled), the mathlib gate (20 formulas, docs in sync), the regenerated knowledge pack (version 35), 54 bilingual documents, the layer check of 22 packages, assets and changelog. STK oracle measurements were not run.

### Limitations

- The interpolation is checked only against closed-form polynomials and independent calculations, not against an owner-run CSPICE comparison, so its accuracy is `unverified`.
- OEM is not wired yet: OEM computability and interpolation, then the import command, are the next iterations.

## [0.1.103] - 2026-12-17

### Changes

- Plan stage P1b/P3 (scientific exchange), first step of the owner-chosen CCSDS OEM ephemeris import: new `formats::timecode` reads CCSDS 301.0-B-4 ASCII time codes A (`YYYY-MM-DDThh:mm:ss[.d..d][Z]`) and B (`YYYY-DDDThh:mm:ss[.d..d][Z]`) in a declared time system and returns the exact internal TAI `Epoch`. Until now `formats::ccsds` only checked that an epoch contained a `T`, so no OEM, OPM or OMM epoch could be placed on the TAI timeline.
- Time systems: UTC through the versioned leap-second table; TAI, TT and GPS as fixed clock offsets (`ClockReading`); TDB through the existing `stkcraft-time` single-sine model (unverified accuracy). `TimeSystem::parse` accepts UTC, TAI, TT, GPS and TDB in any ASCII case; GMST, MET, MRT, SCLK, TCB, TCG and UT1 are recognised and refused as `unsupported_time_system`; any other name is `unknown_time_system`.
- Rules: the full date and time of day are required; at most nine fractional-second digits, finer precision is refused rather than rounded; second 60 only in UTC and only on a leap second in the table; from 2027-05-20 on it is refused as `leap_second_after_freeze`; UTC before 1972 is `before_utc_table`; impossible dates and times of day have their own classes. Calendar arithmetic goes through chrono. Input is capped at 64 ASCII bytes and never panics.
- DEBUG: `formats::timecode::parse_ascii_time` records the time system, byte length, code variant (calendar or day of year) and leap-second flag, and the TAI epoch or an error class; `formats::timecode::TimeSystem::parse` records the length and the parsed system or error class. Neither records the raw text.
- Nothing calls the new module yet: OEM/OPM/OMM parsing and every command are unchanged.

### Migration

- None. This is new public API in `stkcraft-formats`.

### Validation

- 6 new `formats` tests: the internal origin is 2000-01-01T00:00:00 UTC = 00:00:32 TAI = 00:01:04.184 TT = 00:00:13 GPS, and 2026-01-01T00:00:00 UTC = 00:00:37 TAI; J2000.0 TDB maps to zero TDB seconds in the time crate's model within 1e-6 s; calendar and day-of-year codes name the same instant (including 2024-02-29 and the 2016-12-31 leap second) and one fractional nanosecond is one nanosecond; the 2016-12-31 leap second is 1.5 s after 23:59:59 and 0.5 s before the next midnight, 2015-06-30 23:59:60 is accepted, 2016-06-30 23:59:60 is not in the table, 2027-05-19T23:59:59.999999999 is one nanosecond before 2027-05-20, and 23:59:60 on 2027-06-30 and 2030-12-31 is refused; 16 malformed or hostile codes and an over-length code are refused with their classes; time-system names are parsed or refused by class; a trace test checks the records and that the raw text is absent.
- Mutation check (10 mutations, restored with nothing left in the source): TT read as TAI; GPS read as TAI; TDB counted from midnight instead of noon; no freeze check; second 60 allowed outside UTC; fractional digits unscaled; no length cap; UT1 no longer recognised; the raw text traced. Each failed at least one test. The tenth (the explicit nine-digit guard widened) survived as an equivalent mutant: the checked digit subtraction added in this iteration refuses the same inputs as `too_precise`.
- `stkcraft-formats` 44 unit tests pass; `cargo clippy -p stkcraft-formats --all-targets -D warnings` is clean.
- Complete local `cargo xtask ci` passes (Windows): fmt, `clippy -D warnings`, whole-workspace tests 919 passed and 22 ignored (external kernels or specific GPUs, not enabled), the mathlib gate (19 formulas, docs in sync), the regenerated knowledge pack (only its version fields changed), WASM, 54 bilingual documents, the layer check of 22 packages, assets and changelog. STK oracle measurements were not run.

### Limitations

- Not yet wired into OEM, OPM or OMM epochs, and no command imports an OEM; those are the next iterations (OEM computability and interpolation, then the import command).
- Truncated time codes, the binary CCSDS time codes (CUC, CDS, CCS) and writing time codes are not implemented. TDB conversion goes through f64 seconds and the unverified single-sine model.

## [0.1.102] - 2026-12-17

### Changes

- The nutation series and the equation of the equinoxes move to `stkcraft-mathlib`, the single implementation `docs/mathlib.md` requires: new public `nutation_truncated(julian_centuries_tt) -> Option<[dpsi, deps]>` and `equation_of_equinoxes(dpsi, julian_centuries_tt)`. `frames` (nutation matrix, TEME, GAST) now calls them and its own copy is removed; mathlib's `teme_to_icrf` uses the same equation of the equinoxes. Values are bit-for-bit unchanged.
- Corrected provenance: the series is the four-term low-accuracy nutation of Meeus 1998, Astronomical Algorithms (2nd ed.), ch. 22 (stated accuracy about 0.5" in dpsi and 0.1" in deps), not a truncated IAU 2000A as the `frames` module comment said. The comment now says so.
- New registry entry `frames.nutation.truncated` (book source, published test vector, used by `crate:stkcraft-frames` and `command:propagate.compute`); the catalog has 19 formulas. `docs/mathlib.md` (regenerated block) and `docs/en/mathlib.md` list it and the new count.
- Bounds: the series accepts |T| up to 1e14 s of TT (the precession bound) and returns `None` for non-finite input; `frames` maps that to `TimeOutOfRange` in the nutation matrix, TEME and GAST. In practice the UTC conversion and the precession already reject such epochs.
- DEBUG: `mathlib::frames::nutation_truncated` records Julian centuries of TT and time scale, the angles in rad, or an error class (`non_finite`, `time_out_of_range`, `non_finite_result`). The equation of the equinoxes is pure and covered at the `frames::gast`, `frames::transform` and `mathlib::frames::teme_to_icrf` boundaries.

### Migration

- None. `frames::transform` and `frames::gast` keep their signatures and values; the nutation functions are new public mathlib API.

### Validation

- New mathlib tests: the 1987-04-10 0h TD example of Meeus ch. 22 (dpsi -3.788", deps +9.443" from the full series) within the stated 0.5" and 0.1"; over two centuries the angles stay inside the sum of the term amplitudes (18.96", 9.96") and exceed 17" and 9"; non-finite and out-of-range input returns `None`; the equation of the equinoxes equals dpsi cos eps_A; the registry entry cites Meeus and names `frames` as a user; a trace test covers the success and `time_out_of_range` records.
- New `frames` tests: at four epochs from 1990 to 2047 the `frames` nutation and equation of the equinoxes equal mathlib's exactly and GAST - GMST equals the mathlib equation of the equinoxes within 1e-12 rad; a trace test checks that a TOD transform leaves the mathlib nutation record with its time argument.
- Before the migration the registry test failed (no `frames.nutation.truncated` entry); the `frames` consistency tests could not compile without the mathlib functions.
- Mutation check (9 mutations, each failing at least one test; restored with nothing left in the source): the 2L sun term sign in dpsi; the 2L sun term sign in deps; the node rate sign; no range bound; no obliquity in the equation of the equinoxes; no equation of the equinoxes in mathlib's TEME chain; the nutation trace renamed; `frames` dropping deps; GAST without the equation of the equinoxes.
- `frames` 32 and `stkcraft-mathlib` 48 unit tests, the catalog and gate tests pass; `cargo xtask mathlib --check` passes (19 formulas, docs in sync).
- Complete local `cargo xtask ci` passes (Windows): fmt, `clippy -D warnings`, whole-workspace tests 913 passed and 22 ignored (external kernels or specific GPUs, not enabled), the mathlib gate (19 formulas, docs in sync), the regenerated knowledge pack (knowledge version 33 to 34 for the new registry entry), WASM, 54 bilingual documents, the layer check of 22 packages, assets and changelog. STK oracle measurements were not run.

### Limitations

- The series is low accuracy (about 0.5", `unverified` in this code base) and is not the IAU 2000A model that `docs/architecture.md` targets for MOD/TOD (< 1 mas). Replacing it with IAU 2000A/2000B is separate work; the mathlib entry and its tests make the current model explicit.
- GMST and the Earth-rotation chain are still implemented in `frames` without a mathlib entry.

## [0.1.101] - 2026-12-16

### Changes

- Single implementation of the IAU 2006 precession, mean obliquity and frame bias, as `docs/mathlib.md` requires: `frames` now calls `stkcraft-mathlib` (`precession_iau2006`, `mean_obliquity_iau2006`, `frame_bias_icrf_to_j2000`) and its own constants and polynomial copies are removed. `mean_obliquity_iau2006` and `frame_bias_icrf_to_j2000` are now public in mathlib. `stkcraft-frames` gains a dependency on `stkcraft-mathlib` (both L0). The public `frames::frame_bias_icrf_to_j2000` keeps its signature.
- Numerical effect: `frames` now includes the t^5 terms of the P03 precession angles and the IAU 2006 obliquity that its copies omitted. They are about 1e-12 rad at one century from J2000.0 and below 1e-15 rad near 2026, so MOD, TOD, TEME and ITRF results change only at that level.
- Transforms to or from MOD, TOD, TEME and ITRF at epochs more than 1e14 s of TT from J2000.0 (about 3 million years) now return `FrameError::TimeOutOfRange` instead of a matrix built from polynomials far outside their range. ICRF to J2000 is unaffected (the bias has no time argument).
- To keep the dependency one-way, mathlib no longer has test dependencies on `frames`, `math` or `time`. Its two cross-checks against `frames` would now compare mathlib with itself and are removed; the TEME to ICRF cross-check moved to `frames`, where the `frames` chain (its nutation matrix and equation of the equinoxes) is compared with mathlib's independently written `teme_to_icrf`.
- DEBUG: the precession is traced by mathlib as `mathlib::frames::precession_iau2006` on every `frames` transform that needs it (TT seconds and time scale in, the matrix or error class out); a range failure is traced at `frames::transform` with error class `time_out_of_range`. The mean obliquity and frame bias are pure and covered at the `frames::transform` and `mathlib::frames::teme_to_icrf` boundaries.

### Migration

- None for callers of `frames::transform`, other than the new `TimeOutOfRange` for epochs millions of years away. No project-file or protocol change.

### Validation

- New `frames` tests: at -5, 0.26 and 5 centuries the `frames` mean obliquity equals mathlib's exactly and the ICRF to MOD matrix equals mathlib's P B within 1e-15, with the bias equal element by element; transforms to and from MOD, TOD and TEME at 2e14 s of TT are `TimeOutOfRange` while ICRF to J2000 still succeeds; `frames` TEME to ICRF matches mathlib `teme_to_icrf` at four epochs from 1990 to 2047 within 1e-7 km (one epoch has dpsi above 5"); a trace test checks the mathlib precession record and the `time_out_of_range` transform record.
- New mathlib test: the frame bias matches the published IERS rb matrix within 1e-14 and the obliquity matches 84381.406" at J2000.0 and the published polynomial at one century.
- Before the migration the obliquity test and the out-of-range test failed (the `frames` copy lacked the t^5 term and the range bound); the TEME cross-check already passed.
- Mutation check (8 mutations, each failing at least one test; restored with nothing left in the source): `frames` back on its old obliquity polynomial; an identity matrix instead of the range error; an identity frame bias; centuries passed as seconds; no obliquity in the equation of the equinoxes; the bias right-ascension sign flipped in mathlib; the obliquity t^5 sign flipped; the precession trace renamed.
- `frames` 30 and `stkcraft-mathlib` 45 unit tests pass.
- Complete local `cargo xtask ci` passes (Windows): fmt, `clippy -D warnings`, whole-workspace tests 908 passed and 22 ignored (external kernels or specific GPUs, not enabled), the mathlib gate (18 formulas, docs in sync), the regenerated knowledge pack (only its version fields changed), WASM, 54 bilingual documents, the layer check of 22 packages (frames to mathlib is L0 to L0), assets and changelog. STK oracle measurements were not run.

### Limitations

- The nutation series stays in `frames` and is truncated; it has no mathlib entry and its accuracy is unmeasured (`unverified`). GMST and the Earth rotation chain are not migrated.
- The mean obliquity and frame bias are public mathlib functions without registry entries of their own; they are covered by the `frames.precession.iau2006` and `frames.teme.icrf` sources and tests.

## [0.1.100] - 2026-12-16

### Changes

- Corrected the IAU 2006 precession in `stkcraft-mathlib` (numerical behaviour change of `precession_iau2006` and `precession_angles_iau2006`), the limitation recorded in 0.1.73. The matrix P = R3(-z_A) R2(theta_A) R3(-zeta_A) is now written with frame (passive) rotations, as `frames` has been since 0.1.73, so it is no longer applied in the inverse direction. The zeta_A and z_A constant terms now carry the published signs (zeta_A = +2.650545", z_A = -2.650545", Capitaine, Wallace & Chapront 2003). The polynomial argument is now Julian centuries of TT: the function had divided TT seconds by the seconds in a Julian millennium, which made every angle 1000 times too small; this fourth defect was found while writing the tests and was not in the 0.1.73 note. The input is TT seconds since J2000.0 and the matrix excludes the frame bias, as its documentation now says.
- `teme_to_icrf` is now a TEME to ICRF rotation: r_ICRF = B^T P^T N^T R3(-E_e) r_TEME with frame bias, IAU 2006 precession, nutation and the equation of the equinoxes E_e = dpsi cos eps_A, the same chain as `frames`. The GMST (Earth rotation) term is gone; it does not belong to the quasi-inertial TEME frame. The nutation angles are inputs so the nutation series stays implemented once, in `frames`. The IAU 2006 mean obliquity and the IERS 2010 frame bias are computed in mathlib. Non-finite input, |TT| above 1e14 s and nutation angles above 1e-2 rad return `None`. The `frames.teme.icrf` formula, symbols and inputs describe the new chain; ids and sources are unchanged.
- New DEBUG traces `mathlib::frames::precession_angles_iau2006`, `mathlib::frames::precession_iau2006` and `mathlib::frames::teme_to_icrf`: TT seconds and time scale, nutation angles in rad, source and target frames, input and output states in km and km/s, the angles or the row-major matrix, or an error class (`non_finite`, `time_out_of_range`, `nutation_out_of_range`, `non_finite_result`). The pure helpers (frame rotations, mean obliquity, frame bias) are covered at the `teme_to_icrf` boundary. `stkcraft-mathlib` gains a dependency on `stkcraft-trace` (L0) and test-only dependencies on `stkcraft-frames`, `stkcraft-math` and `stkcraft-time` (L0).
- No product code calls these functions (only the formula registry and tests), so application results are unchanged.

### Migration

- `stkcraft_mathlib::formulas::frames::teme_to_icrf` changed from `(state, epoch_seconds_since_j2000)` to `(state, tt_seconds_since_j2000, [dpsi, deps])`; callers supply the nutation angles in radians. There are no callers outside mathlib.

### Validation

- 7 new mathlib tests: the P03 angles at J2000.0 and at one century match the published polynomial terms; precession with the published IERS rb bias matrix matches the ERFA pmat06 test matrix (TT = MJD 50123.9999) within 5e-8; over 26 years the J2000 equinox moves east and north at the published annual rates (about 46.12"/yr, 20.04"/yr) within 2"; P times the `frames` bias matches the `frames` ICRF to MOD matrix at one century within 1e-11; `teme_to_icrf` matches the `frames` TEME to ICRF transform at four epochs from 1990 to 2047 within 1e-7 km and 1e-10 km/s, with the nutation angles read back from the `frames` MOD to TOD matrix (one epoch has dpsi above 5"); half a sidereal day changes the rotated position by only about 2.3 m (precession), where a GMST term would move it about 14 000 km; hostile inputs return `None`; two trace tests cover success and failure records. Two existing tests were updated for the century argument and the new signature.
- The five numerical tests (angles, pmat06, equinox direction, century cross-check, TEME cross-check) failed on the unchanged mathlib code, which is identical on this line since 0.1.73.
- Mutation check (9 mutations, each failing at least one new test; restored with nothing left in the source): active precession rotations; swapped constant terms; millennium divisor; GMST back in the TEME chain; no equation of the equinoxes; inverted nutation; no frame bias; untransposed chain; the TEME trace losing its error class.
- `stkcraft-mathlib` tests: 46 unit tests and the catalog and gate tests pass.
- Complete local `cargo xtask ci` passes (Windows): fmt, `clippy -D warnings`, whole-workspace tests 905 passed and 22 ignored (external kernels or specific GPUs, not enabled), the mathlib gate (18 formulas, docs in sync), the regenerated knowledge pack (only its version fields changed), WASM, 54 bilingual documents, the layer check of 22 packages, assets and changelog. STK oracle measurements were not run.

### Limitations

- `frames` still has its own copies of the precession polynomials (without the t^5 terms), mean obliquity and frame bias. Making `frames` call mathlib, as the single-implementation rule in `docs/mathlib.md` requires, is a separate migration; the registry `used_by` entries for these formulas are unchanged.
- Callers of `teme_to_icrf` must supply nutation angles; the `frames` series is truncated and its accuracy is unmeasured (`unverified`). Velocity is rotated with the same matrix and the frame rotation rate (about 1e-11 rad/s) is neglected.
- The cross-entry consistency tests planned for 0.1.100 in the 0.1.99 note move to the next version.

## [0.1.99] - 2026-12-15

### Changes

- Plan stage P1b (acceptance clause "missing dependencies are refused before solving"): access already checked its dependencies at both window bounds, but the orbit report failed at its first bad sample with a bare scenario error that named neither a bound nor a minute.
- report: before any interior sample, the orbit report resolves its target at the first and last report time through the same `resolve_checked` path as its rows (`orbit_preflight`, DEBUG trace `report::preflight`: bound, minutes, time scale, frame and report kind in; available or the error class out). A bound failure is `ReportError::Dependency`: "report dependency unavailable at the {start|stop} bound (M min): ..."; a failure inside the range after both bounds passed is `ReportError::InteriorDependency`: "report dependency unavailable inside the interval at M min: ...". Both keep the cause text, have error class `dependency`, and return no partial report. `generate_with_resolver` gains the DEBUG trace `report::generate_with_resolver`: report kind, time range and window count in; the row count or the error class and `failed_at_minutes` out, never target names or error text. The object inventory report resolves no states and is unchanged.
- engine: `report.generate` and `report.chart` keep the mission snapshot and carry these texts. The coordinate-system and control-protocol documents (zh/en) are updated.

### Migration

- An orbit report's state-resolution failure now starts with "report dependency unavailable at the ... bound" or "... inside the interval at M min" and keeps the cause.

### Validation

- New report test: for a sample-satellite orbit report over 0 to 60 minutes on a 6-minute grid, a resolver failing after minute 50 fails at the stop bound (60 min) with `Dependency` and at most 2 resolver calls, one failing before minute 1 fails at the start bound (0 min), one failing only between minutes 20 and 25 fails with `InteriorDependency` at minute 24 with a state-error source, and a working resolver gives 11 rows; the preflight and generate traces are checked in order for bounds, classes and minutes, and no trace holds the target name or the cause text.
- New engine test: in a GUI session before GM verification is published, `report.generate` for an element satellite's orbit report is refused at the start bound (0 min) as a dependency error that keeps "pending background PCK verification", only the start bound is preflighted, and the trace has class `dependency` and `failed_at_minutes` 0 with no name or cause; after publication the report succeeds.
- Mutation check (7 mutations, each making the tests fail; they pass after restoring, with nothing left in the source): the preflight removed; the bounds swapped; an interior failure reporting the wrong minute; the interior class not `dependency`; the traced minute dropped; the wrong preflight trace class; a bound failure not wrapped.
- Full `cargo xtask ci` passed (fmt, clippy `-D warnings`, all tests, including report 11, engine 191 (5 ignored), CLI integration 45 and control channel 23, with the remaining suites passing; WASM, mathlib, knowledge, 54 bilingual documents, layers for 22 packages, assets and changelog checks). Ignored external-kernel and GPU tests were not enabled; no STK oracle measurement was run.

### Limitations

- The cross-entry consistency test (the same object and minute across commands, tracks, reports, scenes, the control channel and the CLI) is left for 0.1.100.
- The CCSDS science exchange (`formats::ccsds` has no caller in any entry point yet) waits for the owner to choose which message comes first.

## [0.1.98] - 2026-12-15

### Changes

- Plan stage P1b (the chain-coverage gaps listed in 0.1.88, part two, as the owner decided): a body without a state at the epoch keeps the rule that no trajectory is sampled, but it is labelled instead of dropped silently; access names the minute when a dependency fails inside the interval.
- ephem: `TrajectoryUnavailable` gains a fixed `reason_class`. engine: a body without a state at the epoch is `uncovered_at_epoch` when a loaded SPK describes it (the text says SPK data describes it at other times or through another edge) and `not_kernel_described` otherwise; the window classes are `window_unestimable` and `window_precision`; the GUI's background sampling uses `outside_sampled_coverage`. The `trajectory.sample` diagnostic record carries the class.
- render: `add_body_trajectories` notes a trajectory whose body or host is not in the scene ("{id}: SPK trajectory not drawn (body has no kernel state at the epoch)", with its own text for a missing host), and notes every `uncovered_at_epoch` body on its own; the count note stays. New DEBUG trace `render::add_body_trajectories`: host catalog id, trajectory and unavailable counts and the `uncovered_at_epoch` count in; drawn trajectories, paths, missing bodies or hosts and notes added out.
- access: new `AccessError::InteriorDependency { minutes, source }` with the text "access dependency unavailable inside the interval at M min: ..." and error class `dependency`; a state resolution failing in the sampling loop or in boundary refinement is wrapped by the new `interior_dependency` (DEBUG trace `access::interior_dependency`: minutes, time scale and source class) and no windows are returned; the `access::compute_access_with_resolver` trace carries `failed_at_minutes` on failure.
- The coordinate-system document (trajectory classes and notes, interior dependencies and non-Earth hosts) and the control-protocol document (the `access.compute` row) are updated in zh and en.

### Migration

- An access dependency failing inside the interval is `InteriorDependency` instead of the bare scenario error; its text starts with "access dependency unavailable inside the interval at M min:" and keeps the cause, and its error class changes from `scenario` to `dependency`.
- New scene notes: one for a trajectory not drawn and one per `uncovered_at_epoch` body. Constructing `TrajectoryUnavailable` needs `reason_class`.

### Validation

- New access test: with a resolver failing only between minutes 2 and 4, both bounds pass the preflight and the computation fails with `InteriorDependency` at a minute in (2, 4] with a scenario source and the cause in its text; the compute trace has class `dependency` and the same `failed_at_minutes`, `access::interior_dependency` records the source class `scenario`, and no trace holds object names or the cause text; a second test puts a window boundary exactly halfway between two samples with a resolver failing only near it, and the error names the minute the boundary refinement actually failed at, not a bracket end.
- New engine tests: with Titan's edge covering only one to three days after the epoch, Saturn's trajectory batch has no Titan, Titan is `uncovered_at_epoch` and Rhea, without SPK data, `not_kernel_described`; with a hole in Titan's chain inside the interval, `access.compute` for a lunar facility and a Titan element satellite is refused as a non-Earth host, traced as `non_earth_host`, with no interior-dependency record.
- New render test: a trajectory whose body is not in the scene is not drawn and is noted "not drawn", an `uncovered_at_epoch` body has its own note while a `not_kernel_described` one has none, the count note stays, and the trace records one missing, none drawn and three notes.
- Mutation check (9 mutations, each making the tests fail; they pass after restoring, with nothing left in the source): the classes swapped; an undrawn trajectory dropped silently; the per-body note missing; the traced missing count always 0; interior failures not wrapped; the sampling loop reporting the previous minute; refinement reporting the interval end (it survived the first run and was caught once the refinement test was added); the traced minute dropped; the satellite non-Earth check removed.
- Full `cargo xtask ci` passed (fmt, clippy `-D warnings`, all tests, including access 18, render 85 (5 ignored), engine 190 (5 ignored), ephem 64 (8 ignored), CLI integration 45, automation 16 plus control channel 23, with ui-egui and the remaining suites passing; WASM, mathlib, knowledge, 54 bilingual documents, layers for 22 packages, assets and changelog checks). Ignored external-kernel and GPU tests were not enabled; no STK oracle measurement was run.

### Limitations

- A body without a state at the epoch still gets no sampled trajectory (the owner's decision); access geometry still supports only Earth hosts.
- Every chain-coverage gap listed in 0.1.88 is now handled; the remaining queue is empty and work returns to the project plan.

## [0.1.97] - 2026-12-15

### Changes

- Plan stage P1b (the chain-coverage gaps listed in 0.1.88, part one): `kernel.trajectory` failed as a whole on any coverage hole; the breadth-first chain search taking another route when one edge does not cover the time was untested; and exploration found that, at a time between two of a body's own segments, the host-resolver error judged by the span of those segments and wrongly said another edge did not cover the time.
- engine: `chain_gap_class` tells three classes apart: `own_segment_covers` (one of its own segments covers the time and another edge ends; text unchanged), `inside_own_gap` (inside the span of its own segments but in none of them; the error names "a gap between its own segments" and asks for data covering that time) and `outside_own_coverage` (text unchanged). The own-segment test and "is kernel-described" share `segment_describes`; the DEBUG trace adds the own-segment count and still records no names or paths.
- engine: the segment-boundary index is one function with a DEBUG trace, `spk_coverage_boundaries` (at most 200000 boundaries), shared by body trajectories and `kernel.trajectory`.
- `kernel.trajectory`: a sample with no SPK route no longer fails the command; it becomes an entry with only `et` and `covered: false`, and covered samples carry `covered: true`. When coverage has a hole between two covered samples (probed once between consecutive segment boundaries, at most 10000 probes), one `covered: false` entry is inserted inside it; a continuous hand-off between kernels is not a hole. The reply gains `gaps`; when every sample is uncovered it fails with "every sample from startEt to stopEt is outside the SPK state coverage". New DEBUG trace `engine::kernel_trajectory`: NAIF ids, time range, entries, gaps, probes, frame and the outcome class (ok/all_uncovered/probe_limit/error class), never paths.
- The coordinate-system document (chain-coverage paragraph: NAIF priority without retry, the three gap classes) and the control-protocol document (a new `kernel.trajectory` note) are updated in zh and en.

### Migration

- `kernel.trajectory` succeeds over a partly covered range, with `covered: false` entries, where it used to fail as a whole; every sample gains `covered`, the reply gains `gaps`, and `count` includes uncovered entries; the all-uncovered error text changes.
- At a time between two of a body's own segments the host-resolver error text changes (it used to blame another edge).

### Validation

- New engine tests, against values summed by hand over the edges and rotated by the frame bias: with a direct Titan -> solar-system barycentre edge and the route through Saturn's barycentre both loaded, the latter loaded later and covering one day either side of the epoch, positions and velocities inside the window (the epoch and +/-1439 min) equal the hand sum through Saturn's barycentre and `kernel.state` names that edge's file, outside it (+/-2 days) they equal the direct route's hand sum and name the direct file, and `kernel.trajectory` across both hand-offs has no gap; where the higher-priority Titan -> Saturn barycentre edge covers the time but Saturn barycentre -> SSB does not, the direct route is not retried, the host resolver says another edge does not cover the time, and `kernel.trajectory` marks that time uncovered instead of failing; with Titan's own edge split by a one-hour hole, the error inside the hole names a gap in its own data and no other edge, after the hole it equals the hand sum again, `kernel.trajectory` across the hole is covered/uncovered/covered with the uncovered entry inside the hole, a range only inside the hole fails as all uncovered, and the trace holds `inside_own_gap` (two own segments) and ok/all_uncovered with no names or paths.
- CLI integration test: `kernel --trajectory` over a range past the coverage succeeds with `count` 4 and `gaps` 1, the last entry uncovered and without a state; a covered range has `gaps` 0. The existing `kernel.trajectory` tests (including two samples across a hand-off between kernels and "outside" when everything is outside the coverage) pass unchanged.
- Mutation check (8 mutations, each making the tests fail; they pass after restoring, with nothing left in the source): the gap class judged by the span again; the own-gap text lost; `SpkSet` keeping the earlier-loaded segment; a probed hole not inserted; a hole inserted at every boundary; all-uncovered accepted; holes not counted in `gaps`; the wrong trace outcome.
- Full `cargo xtask ci` passed (fmt, clippy `-D warnings`, all tests, including engine 188 (5 ignored), ephem 64 (8 ignored), CLI integration 45, automation 16 plus control channel 23, with render, ui-egui and the remaining suites passing; WASM, mathlib, knowledge, 54 bilingual documents, layers for 22 packages, assets and changelog checks). Ignored external-kernel and GPU tests were not enabled; no STK oracle measurement was run.

### Limitations

- The `kernel.trajectory` probe limit (10000) has no test of its own, and the synthetic tests cannot produce `OutOfRange`, so treating it as uncovered is untested. Body trajectories still insert a gap sample conservatively at every segment boundary.
- 0.1.98 continues: a body that cannot be placed at the epoch is labelled in trajectories instead of silently dropped, and access names the minute of a dependency failure inside the interval.

## [0.1.96] - 2026-12-15

### Changes

- Plan stage P1b (remaining-queue row "the CLI `render` uses minute 0"): the CLI `render` could only draw the sample scenario at minute 0 and skipped the checks every other headless image runs; the app's `--screenshot` assigned `--minutes` directly, so NaN was drawn; the control channel and the app each had their own post-build checks, in different orders.
- automation: new `set_headless_minutes` sets the drawn time through `time.set`, the engine's one time rule (a finite number); its DEBUG trace `automation::set_headless_minutes` records the requested minutes (null when not finite), whether they are finite, the class (set/invalid_time) and the minutes the engine now holds. New `check_headless_world` records the first scene notice with the engine, refuses a scene with a notice (`refused_notice`), then refuses an undrawn element satellite (`refused_elements`), and on success returns the analytic catalog ids; its DEBUG trace `automation::check_headless_world` records object, path and notice counts, the class and the analytic ids, never names or text. The control-channel `ui.screenshot` uses it, with unchanged classes and texts.
- CLI: `render --minutes M` (default 0, negative values allowed) sets the time through `set_headless_minutes`, builds the world at the engine's current time, and runs the SPK mission check and `check_headless_world`; a refusal creates no directory and writes no file. New DEBUG trace `cli::render`: pixel size, requested minutes, the TAI epoch drawn, the outcome class (written/invalid_size/invalid_time/refused_*/scene_error/io_error/render_error) and the EOP source, never the output path.
- App: `--minutes` goes through `set_headless_minutes`; `--screenshot` uses `check_headless_world` (scene notice first, then element satellites).
- The app's `--screenshot` and the CLI `render` print `wrote <path> (minutes: M, eopSource: …)`, plus `analyticBodies` when analytic bodies are drawn. The coordinate-system and control-protocol documents (zh/en) are updated.

### Migration

- The app's `--screenshot` and the CLI `render` output lines gain `minutes`.
- The app's `--minutes NaN`/`inf` is now refused (it was used as given).
- The CLI `render` can now refuse a scene with a notice or an undrawn element satellite (the sample scenario has neither, so its output is unchanged); the CLI now depends on `stkcraft-automation` and `stkcraft-trace` (both workspace crates).
- When the app's scene has both a notice and an undrawn element satellite, the reported reason is now the notice, as in the control channel.

### Validation

- New tests: the three `check_headless_world` classes, the scene notice checked before element satellites, trace counts and classes without names or text, and exactly one refusal in the engine's diagnostic log for a notice; `set_headless_minutes` accepting 30 and -15, refusing NaN and infinity with the engine time unchanged, and its traced classes and minutes; a CLI unit test in which minutes 0 and 30 write different PNGs, NaN and a zero width are refused without rewriting an existing file, and the `cli::render` trace has the classes, minutes, EOP source and differing epochs but no path, with both written images passing the shared checks; CLI integration tests in which `--minutes -15` and `30` print their minutes and draw different images, `NaN` and `inf` fail without rewriting the file, and `render_writes_a_png` asserts `minutes: 0`. The existing control-channel screenshot tests pass unchanged.
- Mutation check (9 mutations, each making the tests fail; they pass after restoring, with nothing left in the source): CLI drawing minute 0; CLI assigning the minutes directly; CLI skipping the shared checks; the CLI line without minutes; the CLI trace always `written`; the shared check order swapped; the scene notice not recorded; the shared-check trace class always `ok`; `set_headless_minutes` assigning directly.
- Full `cargo xtask ci` passed (fmt, clippy `-D warnings`, all tests, including automation 16 plus control channel 23, CLI 1 unit plus 45 integration, engine 185 (5 ignored), render 84 (5 ignored), scenario 64, with ui-egui and the remaining suites passing; WASM, mathlib, knowledge, 54 bilingual documents, layers for 22 packages, assets and changelog checks). No STK oracle measurement was run.

### Limitations

- The app's `--screenshot` call sites in its `main` have no test of their own; they call the tested shared functions above.
- The CLI `render` still draws only the sample scenario and loads no kernels, so it samples no body trajectories.
- Remaining queue: the chain-coverage gaps listed in 0.1.88.

## [0.1.95] - 2026-12-15

### Changes

- Plan stage P1b (owner decision: `body.set` for all 32 bodies, project file bumped to schema 12): the display central body could only be Earth, Sun or Moon, the three values the schema-11 project file could hold.
- scenario: `CentralBody` has the 32 typed bodies (Earth, Sun and Moon first), mapping one to one onto `BodyId`; project files store the catalogue id (such as `titan`); `allowed_in_schema_11` is new. `SCENARIO_SCHEMA_VERSION` is 12 and `LEGACY_SCENARIO_SCHEMA_VERSION` is 11: schema 12 loads directly, schema 11 is migrated on load and its central body must be earth, sun or moon (otherwise the file is corrupt), the input bytes are never modified, and saving always writes 12; other versions are refused as before. The DEBUG trace `scenario::load_schema` records the version, the class (current/migrated_from_11/unsupported/corrupt/too_large/invalid) and the central body NAIF id, never names, paths or error text.
- engine: `body.set` and `scenario.set centralBody` accept any typed body; other names are refused with "expected one of the 32 typed bodies …" and leave the scenario unchanged. The `engine::body_param` trace records an error class instead of error text. The display central body still never changes the owner in state replies.
- GUI: an engine central body beyond the three (set over the control channel or loaded from a schema-12 file) reaches the view; a body the user chose in the GUI still wins. The coordinate-system and control-protocol documents (zh/en) are updated.

### Migration

- Project files are saved as schema 12, which older versions of the program cannot open; schema-11 files open and become schema 12 on the next save.
- Bodies `body.set`/`scenario.set` used to refuse (such as `mars` or `pluto`) are now accepted; the `body_param` refusal text changes.

### Validation

- New tests: parsing all 32 bodies (case and whitespace), the one-to-one mapping onto `BodyId`, file names equal to catalogue ids, the schema-11 flag; a schema-12 save and load for every body; a schema-11 file migrating with its input unchanged and saving again as 12, mars in schema 11 and phoebe in schema 12 refused, schemas 10 and 13 unsupported, with the traced classes and versions and no text; in the engine mars, titan, pluto and charon set, `centralBody` in `object.state` changing while `body` stays the owner, `scenario.set` setting titan, phoebe refused with the scenario bytes unchanged, a save in schema 12; the control channel accepting `body.set mars` and refusing phoebe; the GUI following an engine titan while a user choice wins. Older tests expecting schema 11 or using mars/pluto as invalid bodies were updated.
- Mutation check (9 mutations, each making the tests fail; they pass after restoring, with nothing left in the source): parsing only the first three bodies; titan mapped to saturn; one body name wrong; the schema-11 migration disabled; schema 11 accepting any body; the schema-11 flag always true; saving schema 11; the load classes swapped; the `body_param` trace recording error text.
- Full `cargo xtask ci` passed (fmt, clippy `-D warnings`, all tests, including scenario 64, render 84 (5 ignored), engine 185 (5 ignored), automation 13 plus control channel 23, ui-egui 118 (1 ignored), CLI 44; WASM, mathlib, knowledge, 54 bilingual documents, layers for 22 packages, assets and changelog checks). No STK oracle measurement was run.

### Limitations

- The dated "schema 11" integration notes in the architecture, design-realignment and file-format parity documents are historical snapshots and are unchanged; parity rows are updated by maintainers in batches.
- Remaining queue: the CLI `render` uses minute 0; the chain-coverage gaps listed in 0.1.88.

## [0.1.94] - 2026-12-15

### Changes

- Plan stage P1b (owner decision: keep zero EOP as the default but label it everywhere): without EOP, Earth-rotation results use UT1-UTC = 0 and no polar motion. State, subpoint, access and report replies already carried `eopSource`, but the 3D, 2D orbit and 2D map views, PNG exports, screenshots, report files and `propagate.track` did not show the default, and the 2D map kept its own copy of the rule.
- scenario: `Scenario::eop_source` is the one rule (`provided`/`zero_default`); its DEBUG trace `scenario::eop_source` records only whether EOP is set and the class, never EOP values. `engine::eop_source` calls it.
- render: `WorldSnapshot::eop_source` and `Scene::eop_source` carry the class (the map sets it from the scenario, the 2D orbit view copies it from the world, a scene not built from a scenario is empty and never labelled); the `render::map_sun` trace uses the same class.
- ui-egui: one localized line "EOP: zero default (UT1-UTC = 0, no polar motion; accuracy unverified); set with eop.set" (all eight language catalogs), shown by `ui::eop_scene_label` after the hidden-body lines and before the analytic-ephemeris label in the 3D, 2D orbit and 2D map views; the galaxy view shows none. PNG exports draw it on the map and 2D orbit images and append it to the status line for 3D; the `ui::export_png_to` trace gains the input `eop_source` and the output `eop_line` (whether the line was drawn, never its text).
- The `ui.screenshot` reply and the `automation::screenshot` trace carry `eopSource`/`eop_source`; the app's `--screenshot` and the CLI `render` print `wrote <path> (eopSource: …)`.
- engine: without EOP, `report.generate` writes `EOP: zero_default (UT1-UTC = 0, no polar motion; accuracy unverified)` under the title of TXT content and as a leading `# ` comment line of CSV content (DEBUG trace `engine::report_content_with_eop`); `report.chart` puts the line in its title; the `propagate.track` reply becomes `{"points": [...], "eopSource": ...}`. The coordinate-system and control-protocol documents (zh/en) are updated.

### Migration

- The `propagate.track` reply changes from an array to an object with the points in `points`.
- Without EOP, `report.generate` CSV content (and the files written from it) starts with a `# EOP: zero_default …` comment line, with the header on the second line; TXT content gains one line under the title; the `report.chart` title gains the line. With EOP set, nothing changes.
- The `ui.screenshot` reply gains `eopSource`; the app screenshot and CLI `render` output lines gain `(eopSource: …)`.

### Validation

- New tests: both classes of the scenario rule and its trace (without EOP values); the class of the render world snapshot, the 2D orbit view and the map (empty for an unavailable Moon map and the default scene); the order of the view lines (hidden bodies, EOP, analytic label, notes), the line shown only for `zero_default`, the Chinese text and the traced classes; map and 2D orbit PNG exports drawing the line without EOP and not after `eop.set`, with `eop_line` and the class traced and no paths; the control-channel screenshot reply and trace giving `zero_default` for the sample and `provided` after `eop.set`; report TXT/CSV content, chart titles and `propagate.track` under both classes, with their trace; the CLI `render` output naming the class. Engine and CLI tests that expected the CSV header on the first line now check the zero-EOP comment line first.
- Mutation check (14 mutations, each making the tests fail; they pass after restoring, with nothing left in the source): the scenario rule swapped; the engine not using the rule; the world snapshot hard-coded to provided; the map hard-coded to provided; the 2D orbit view not copying the class; the view rule ignoring the class; the EOP line after the analytic label; the 3D/2D orbit export and the map export each dropping the line (these first survived and were caught after the export trace gained `eop_line` and export tests were added); the screenshot reply hard-coding the class; the report line never/always written; the chart title unlabelled; a wrong `propagate.track` class; the CLI output hard-coding the class.
- scenario (62 tests), render (84 tests, 5 ignored), engine (184 tests, 5 ignored), automation (13 tests, plus 23 control-channel tests), ui-egui (117 tests, 1 ignored), CLI (44) and app tests pass; complete local `cargo xtask ci` passes (Windows): fmt, clippy `-D warnings`, the WASM check, mathlib, knowledge pack, 54 bilingual documents, the layer check of 22 packages and the asset check; external-kernel/specific GPU ignored tests were not enabled.

### Limitations

- The 3D view and the 3D PNG export need a GPU to run in tests; the 3D export shares its label list with the tested 2D orbit export, but its status-line text has no test of its own. The app's `--screenshot` output line is in the binary's `main` and has no test of its own.
- Remaining queue: `body.set` for all 32 bodies with schema 12; the CLI `render` uses minute 0; the chain-coverage gaps listed in 0.1.88. Analytic bodies under a kernel parent stay refused, as the owner decided.

## [0.1.93] - 2026-12-15

### Changes

- Plan stage P1b (remaining queue row "the trajectory hosts differ per entry"): body trajectories are sampled only about the hosts a caller asks for, and four entries each chose them with their own code: the GUI by view and central body (plus the catalog parent on a globe), the app's headless screenshot by focus plus parent, the control-channel screenshot with a hard-coded `["earth", "sun"]`, and the CLI `render` with none. The results mostly agreed only by coincidence (Earth's catalog parent is the Sun), and no test tied the copies together.
- render: the new `trajectory_hosts(TrajectoryView, focus)` is the one rule: `None` takes none; the solar-system view or the focus `solar-system` takes the Sun; the 2D orbit view takes the focus; a globe takes the focus and its catalog parent. The focus is trimmed and lowercased; a focus outside the catalog is kept as given, without a parent. The DEBUG trace `render::trajectory_hosts` records the view class, whether the focus is a catalog body, the host count and the host ids; ids outside the catalog are recorded as `unknown`, never as their text.
- The GUI's `View::trajectory_view` (the map and galaxy are `None`), the app's `--screenshot` (a globe about the focus), the control-channel screenshot and the CLI `render` (an Earth-globe default camera) all call it. The coordinate-system documents (zh/en) state the rule.

### Migration

- The hosts of the existing entries are unchanged. The CLI `render` now asks for Earth and the Sun, but it loads no kernels and samples nothing without kernel body positions, so its output is unchanged.

### Validation

- New render tests: the hosts for Earth, Titan, Moon and Sun globes, a focus with spaces and capitals, the focus `solar-system`, the solar-system view, the 2D orbit view, `None` and a focus outside the catalog; the trace records the view class, whether the focus is known, the host count and the host ids, with a focus outside the catalog recorded as `unknown` and its text absent.
- New ui-egui test: the trajectory view class of all five views; the GUI Earth globe takes the same Earth and Sun as the control-channel screenshot and the CLI `render`, the solar-system view the same as a `--body solar-system` screenshot, and the map and galaxy none.
- New automation test: with kernel body positions loaded, the control-channel screenshot calls the rule once, with view globe and hosts Earth and the Sun, the same as the GUI Earth globe.
- Mutation check (8 mutations, each making the tests fail; they pass after restoring, with nothing left in the source): the globe parent dropped; a parent added to the 2D orbit view; the focus `solar-system` not mapped to the Sun; no lowercasing; the GUI map mapped to a globe; the control-channel screenshot using another focus; a wrong trace host count; host text outside the catalog written to the trace.
- render (83 tests, 5 ignored), engine (183 tests, 5 ignored), automation (13 tests, plus 23 control-channel tests), ui-egui (115 tests, 1 ignored), CLI (44) and app tests pass; complete local `cargo xtask ci` passes (Windows): fmt, clippy `-D warnings`, the WASM check, mathlib, knowledge pack, 54 bilingual documents, the layer check of 22 packages and the asset check; external-kernel/specific GPU ignored tests were not enabled.

### Limitations

- The app's `--screenshot` call site is in the binary's `main` and has no test of its own; it uses the same tested rule as the GUI globe.
- Remaining queue: the CLI `render` uses minute 0; the chain-coverage gaps listed in 0.1.88. Owner decisions: the `body.set` project-file schema policy, analytic bodies under a kernel parent, whether zero EOP should be refused.

## [0.1.92] - 2026-12-15

### Changes

- Plan stage P1b (SPK policy, owner decision "verify at load"): file loads already refused an SPK without `sha256` (`read_kernel_file`), and the prepared manual SPK and managed kernels are verified too, but the invariant was not stated, the load refusals were not traced, and six downstream sites re-checked it with four different texts; the trajectory diagnostics record also silently dropped sources without a verified identity.
- engine: the new `verified_spk_hash` is the one rule. It states that every insertion path verifies first and that the check stays so a future insertion path cannot use unverified data silently; it refuses with "loaded SPK has no verified SHA-256" (integrity error class). `contains_unverified_spk`, the element host source, file loads, `prepare_verified_spk`, the `kernel.state` source list and the `kernel.bodies` segment listing call it. The trajectory diagnostics record `null` for an unverified source and count `unverified_sources` instead of dropping it. The DEBUG trace `engine::verified_spk_hash` records verified (with the SHA-256) or unverified, without paths.
- `read_kernel_file` has the DEBUG trace `engine::read_kernel_file`: the expectation class (any/spk/non_spk) and whether a hash was given in; the kind and byte count, or the refusal class `refused_missing_hash`, `refused_integrity`, `refused_spk_in_non_spk_slot` or `refused_not_spk` out (other errors give their error class). Paths, names and error text are never recorded. The refusal texts are named constants; "SPK requires an explicit SHA-256", which the GUI matches, is unchanged.
- The control-protocol documents (zh/en) describe the `kernel.load` loading and verification rules.

### Migration

- No behaviour change. The texts of the downstream checks that cannot be reached today ("host SPK is unverified", "SPK source is not verified", "SPK verification identity unavailable") become "loaded SPK has no verified SHA-256"; in the trajectory diagnostics record `source_sha256` is `null` for an unverified source, and `unverified_sources` is new.

### Validation

- 2 new engine tests:
  - `kernel.load` tries an SPK without a hash, with a wrong hash, with `expectedKind: non-spk` and with the right hash, then an LSK with `expectedKind: spk`, without a hash and with the right hash: the replies say an SPK/LSK hash is required, the SHA-256 does not match, and the content is not SPK, with the text the GUI matches unchanged; the trace records refused_missing_hash, refused_integrity, refused_spk_in_non_spk_slot, loaded_spk, refused_not_spk, refused_missing_hash, loaded_other, with the expectation class, the hash flag, the kind and the byte count, without paths or error text. A second SPK is then installed through `prepare_verified_spk`/`install_verified_spk`, and every SPK the engine holds passes `verified_spk_hash` with its own file hash.
  - A memory-backed unverified SPK put into the engine directly: the helper refuses and records unverified; `kernel.state` and `kernel.bodies` refuse with the unified text; the element host source refuses with "SPK graph contains unverified files".
- The existing load refusal tests (in `crates/engine/tests/kernel_integrity.rs`: loaded kernels unchanged after a missing or wrong hash, in-place changes refused) still pass.
- Mutation check (9 mutations, each making the tests fail; they pass after restoring, with nothing left in the source): the helper returning a placeholder hash; a missing hash accepted; the non-spk expectation ignored; the refusal classes swapped; the load classes swapped; the hash flag always true; the element host check skipped; the `kernel.state` source check skipped; the segment listing check skipped.
- engine (183 tests, 5 ignored), automation (12 tests, plus 23 control-channel tests), ui-egui (114 tests, 1 ignored), CLI (44) and app tests pass; complete local `cargo xtask ci` passes (Windows): fmt, clippy `-D warnings`, the WASM check, mathlib, knowledge pack, 54 bilingual documents, the layer check of 22 packages and the asset check; external-kernel/specific GPU ignored tests were not enabled.

### Limitations

- The `unverified_sources` count and `null` hashes of the trajectory diagnostics record have no test that reads the diagnostics record; no path can put an unverified SPK into an engine today, so the field is always 0 in practice.
- Remaining queue: the trajectory hosts differ per entry; the CLI `render` uses minute 0; the chain-coverage gaps listed in 0.1.88. Owner decisions: the `body.set` project-file schema policy, analytic bodies under a kernel parent, whether zero EOP should be refused.

## [0.1.91] - 2026-12-15

### Changes

- Plan stage P1b (SPK policy, owner decision): `object.state` was the only entry that answered an SPK satellite (an ICRF kernel state with owner-relative fields, and `origin` `ssb`/`heliocentric` accepted for SPK satellites only), while the mission state service, access, reports, subpoint, tracks, screenshots and the GUI export all refuse them. As the owner chose, `object.state` now refuses them like every other entry.
- engine: the SPK branch of `object.state` and `kernel_state` are removed. SPK satellites and sensors on them go through the mission state service and get the same reason in ICRF, other frames and body-fixed ("SPK mission state unavailable until coordinate-scale-aware source provenance is implemented"; "SPK sensor state …" for sensors); body-fixed no longer gives its own "SPK satellites support only the ICRF frame". `origin` accepts only `geocentric` for every object, anything else is refused with "global origin conversion unavailable …"; the heliocentric frame check that only SPK satellites could reach is removed with it. `spk_state_wrt_tai` stays for the host resolver.
- The DEBUG trace `engine::cmd_object_state` gains the outcome class `state`/`refused_spk`/`error` (a failure for an SPK satellite or its sensor is `refused_spk`); the error branch records only `error_class`, no longer error text that can carry object names.
- Raw kernel states remain available from `kernel.state` (`target`, `center`, `et` in TDB seconds; TDB-rate velocity; `coordinateConvention: unverified`). The coordinate-system and control-protocol documents (zh/en) are updated.

### Migration

- `object.state` now fails for SPK satellites and sensors on them (it returned an ICRF kernel state with owner-relative fields such as `relativeXKm`). Clients that need the raw data use `kernel.state` with `center` 399 (Earth), the owner's NAIF id or 0 (the SSB).
- `origin` `ssb` or `heliocentric` returns `invalid_params` for every object; it used to work for SPK satellites only.

### Validation

- New regression test `object_state_refuses_spk_satellites_like_every_entry`: for an SPK satellite with a complete verified kernel chain and a sensor on it, `object.state` refuses in icrf, ecef, bodyfixed and origin ssb (the satellite and the sensor each with their own reason), and so do `satellite.state`, `object.subpoint`, `access.compute` and `report.generate`; the scenario bytes are unchanged; `kernel.state` still gives 7000 km; the trace records six `refused_spk`, `state` for a TLE satellite and `error` for an unknown object, without names or error text.
- Migrated tests: the hand sums for SPK spacecraft owned by natural satellites (Moon, Titan) about Earth, their owner and the SSB are checked through `kernel.state`, with `object.state` asserted to refuse; the broken-chain and multi-edge coverage tests check `kernel.state` success and failure at the same ETs; SSB composition and the Earth offset are checked through `kernel.state` with `center` 0, with `object.state` origin ssb refused; the TDB time-axis test checks the TDB velocity of `kernel.state` (`velocityTimeScale: TDB`).
- Mutation check (7 mutations, each making the tests fail; they pass after restoring, with nothing left in the source): the mission service falling back to an analytic state for SPK satellites; the SPK sensor check skipped (the sensor then got the satellite's reason, caught after asserting each reason); the non-geocentric origin restored; a separate body-fixed text again; the trace classes swapped; the trace's SPK flag always false; `spk_object` ignoring sensors.
- engine (181 tests, 5 ignored), automation (12 tests, plus 23 control-channel tests), ui-egui (114 tests, 1 ignored), CLI (44) and app tests pass; complete local `cargo xtask ci` passes (Windows): fmt, clippy `-D warnings`, the WASM check, mathlib, knowledge pack, 54 bilingual documents, the layer check of 22 packages and the asset check; external-kernel/specific GPU ignored tests were not enabled.

### Limitations

- Coordinate-scale-aware SPK mission states are not implemented, so SPK satellites remain unavailable in every mission entry; the coordinate convention of `kernel.state` is labelled unverified.
- Remaining queue: 0.1.92 states and tests once the invariant that every loaded SPK is verified; the trajectory hosts differ per entry; the CLI `render` uses minute 0; the chain-coverage gaps listed in 0.1.88. Owner decisions: the `body.set` project-file schema policy, analytic bodies under a kernel parent, whether zero EOP should be refused.

## [0.1.90] - 2026-12-15

### Changes

- Plan stage P1b (no silent omission): the headless `--screenshot` and the control-channel `ui.screenshot` each carried a near-identical element-satellite track check (refuse when the object or its track is missing), neither tested nor traced. The reason was found with `note.contains(name)`, so a satellite whose name is part of another object's name (for example `SAT` and `SAT-2`) could report the other object's reason.
- automation: the new public `ensure_screenshot_elements_drawn` is the one check, next to `ensure_screenshot_mission_supported` and `ensure_screenshot_scene_supported`; the reason is now the note starting with "name: ", or "element orbit track unavailable" without one. Its DEBUG trace `automation::ensure_screenshot_elements_drawn` records the element satellite count, the class (drawn/missing_object/missing_track) and whether a note gave the reason, never names or note text.
- The control-channel screenshot (still class `refused_elements`) and the app's headless screenshot both call it; the two loops are removed.

### Migration

- The refusal condition and message format are unchanged; with overlapping names the reason now belongs to the right satellite.

### Validation

- 2 new automation tests:
  - With world snapshots built directly: an element satellite that resolves and has a period passes; one that fails to resolve is refused with its own note, not that of `SAT-2`, whose name contains it; one with a state but no period is refused with "track unavailable without verified host GM"; one missing from the world without a note gets the generic reason; a scenario without element satellites passes. The trace records drawn, missing_object, missing_track, missing_object, drawn with the matching note flags and satellite counts, without names or note text.
  - Control-channel screenshot: the sample scenario plus an Earth element satellite without a bound GM is refused (class `refused_elements`, reason starting with that satellite's name, existing file untouched); after binding a verifiable PCK GM the screenshot is written.
- Mutation check (7 mutations, each making the tests fail; they pass after restoring, with nothing left in the source): the object check dropped; the track check dropped; the reason back to substring matching; the generic reason always used; the classes swapped; the trace's note flag wrong; the control-channel screenshot not calling the check.
- automation (12 tests, plus 23 control-channel tests), engine (180 tests, 5 ignored), ephem (64 tests, 8 ignored), ui-egui (114 tests, 1 ignored), render (81 tests, 5 ignored), CLI (44) and app tests pass; complete local `cargo xtask ci` passes (Windows): fmt, clippy `-D warnings`, the WASM check, knowledge pack, 54 bilingual documents, the layer check of 22 packages and the asset check; external-kernel/specific GPU ignored tests were not enabled.

### Limitations

- The app's headless screenshot calls the same tested function, but its call site is in the binary's `main` and has no test of its own.
- Remaining queue: the trajectory hosts differ per entry; the CLI `render` uses minute 0; the chain-coverage gaps listed in 0.1.88. Owner decisions: the `body.set` project-file schema policy, the SPK `object.state` policy, the unverified-SPK policy, analytic bodies under a kernel parent, whether zero EOP should be refused.

## [0.1.89] - 2026-12-15

### Changes

- Plan stage P1b (exports match the view): objects hidden in the sidebar are not drawn in the 3D/Orbit2d views or the 2D map, but the GUI PNG export used the full scenario and still drew them; its refusal checks also ran on the full scenario, so a hidden unverified element satellite or SPK satellite still blocked an export that would not contain it, and a hidden access-line endpoint failed a 3D export as a whole. Extending `body.set` needs a project-file schema policy (an owner decision) and is not part of this iteration.
- ui-egui: the new `StkApp::visible_scenario` is the one visible-scenario filter (it borrows the scenario when nothing is hidden, otherwise removes the hidden objects and the sensors on or aimed at them); its DEBUG trace `ui::visible_scenario` records the hidden-name, object, removed and unknown-hidden-name counts, never names. The 3D/Orbit2d view and the interactive map use it in place of their two copies.
- Export: the element and SPK refusal checks, the 3D world (`export_world` gains a scenario parameter) and the map scene (the new `export_map_scene`) all use the visible scenario. The 3D export's access line goes through the new `export_access_overlay`: with a hidden endpoint the line is left out and the status line says "access line omitted: endpoint hidden"; any other endpoint error still fails the export. Its DEBUG trace `ui::export_access_overlay` records whether an access line is active and the class (none/drawn/endpoint_hidden), never endpoint names.

### Migration

- GUI PNG export only: hidden objects no longer appear in the export, and a hidden unverified element satellite or SPK satellite no longer blocks it; shown again, each refuses as before. Commands, the control-channel/headless/CLI screenshots and project files are unchanged.

### Validation

- 3 new ui-egui tests:
  - With the ISS hidden (and two names not in the scenario), the exported 3D world has the same objects as the view and no ISS, the exported map has no ISS label, and Globe, Orbit2d and map exports write files; the trace's removed count equals what `remove_object` removes and the unknown-name count is 2, with no names; shown again, the scenario is borrowed and the ISS is back in the export.
  - With an unverified element satellite hidden the map export succeeds, and shown again it refuses with the existing pending message without overwriting the file; with an SPK satellite hidden the Globe and map exports succeed, and shown again they refuse with the existing SPK message without overwriting.
  - With the access line's satellite endpoint hidden the Globe export succeeds and notes the omission, and shown again the line is drawn with no note; the trace classes are endpoint_hidden then drawn, with no endpoint names.
- Mutation check (10 mutations, each making the tests fail; they pass after restoring, with nothing left in the source: the filter removing nothing; the view not using the filter; the exported 3D world using the full scenario; the exported map using the full scenario; the export no longer switching to the visible scenario; the element check using the full scenario; the SPK check using the full scenario; a hidden endpoint still failing the export; the trace's removed count wrong; the trace's unknown-name count inverted. In the first round the last one survived (the test hid one existing and one unknown name, so both counts were 1); hiding two unknown names catches it).
- ui-egui (114 tests, 1 ignored), engine (180 tests, 5 ignored), ephem (64 tests, 8 ignored), render (81 tests, 5 ignored), CLI (44), automation (including 23 control-channel tests) and app tests pass; complete local `cargo xtask ci` passes (Windows): fmt, clippy `-D warnings`, the WASM check, knowledge pack, 54 bilingual documents, the layer check of 22 packages and the asset check; external-kernel/specific GPU ignored tests were not enabled.

### Limitations

- The interactive 2D map canvas uses the same filter, but it only paints to the screen and has no testable output, so that call site has no test or mutation check.
- The removed count relies on the sensors `remove_object` removes with their parent, so hiding a satellite and its sensor together does not double-count.
- Remaining queue: the trajectory hosts differ per entry; the element-track refusal is duplicated in the app and automation; the CLI `render` uses minute 0; the chain-coverage gaps listed in 0.1.88. Owner decisions: the `body.set` project-file schema policy, the SPK `object.state` policy, the unverified-SPK policy, analytic bodies under a kernel parent, whether zero EOP should be refused.

## [0.1.88] - 2026-12-15

### Changes

- Plan stage P1b (independent numerical tests for natural-satellite chains): a multi-edge SPK chain's coverage is decided one time at a time by the coverage of every edge, but every synthetic edge in the existing tests covered the same span, so no test had a chain whose edges cover different times. Writing the test found one misleading message: when a middle edge (for example Saturn barycentre -> solar-system barycentre) ends, the host resolver's error reported the span of the body's own segments, which contains the requested time and so read as if the data covered it.
- engine: when the body's own segments cover the requested ET but another edge of the chain does not, the error now says "its own segments cover this ET but another edge of its chain to Earth does not; load SPK data covering the intermediate edges"; when its own segments have ended the text is unchanged. The analytic ephemeris is still never used. A new `chain_gap_class` gives the cause class (own_segment_covers / outside_own_coverage); its DEBUG trace `engine::chain_gap_class` records only the ET and the segment span (TDB seconds) and the class, no names or paths.
- Test fixture: synthetic edges in `owner_chain_tests.rs` can cover only a given ET span (`spk_bytes_spanning`, `Setup::load_spanning`); the records stay on the +/-ET_SPAN line, so the hand sums stay exact.

### Migration

- Only the host-resolver error text changes, and only when a middle edge of the chain does not cover the requested time while the body's own segments do; results, commands and project files are unchanged.

### Validation

- 2 new engine tests, with expected values summed by hand over the edges and rotated by the frame bias:
  - With the Saturn barycentre -> solar-system barycentre edge covering one day either side of the epoch, Titan's host state, mission host and scene position equal the hand sum at the epoch and an SPK probe on Titan resolves; two days either side the host resolver refuses with the new text, the mission host fails (no analytic Titan), the scene lists Titan as unplaceable and the probe state is refused; at 1439 minutes either side they resolve again and equal the hand sum. Contrast: when Titan's own edge ends the old text stays. The trace shows both classes and holds no names or paths.
  - Titan's trajectory about Saturn: with Titan's edge narrowed, every sample with a position lies inside the coverage and equals the hand sum and samples outside are gaps; with Saturn's edge split by a one-second gap, the trajectory carries a gap sample there, never a line across it, and positions on both sides equal the hand sum.
- Mutation check (8 mutations, each making the tests fail; they pass after restoring, with nothing left in the source: `SpkSet` ignoring a segment's stop time; ignoring its start time; the host resolver using the analytic ephemeris for a kernel-described body; the scene no longer marking unplaceable bodies; the trajectory no longer inserting the boundary gap sample; `chain_gap_class` always returning outside_own_coverage; the middle-edge error text lost; the trace recording the wrong class).
- engine (180 tests, 5 ignored), ephem (64 tests, 8 ignored), ui-egui (111 tests, 1 ignored), render (81 tests, 5 ignored), CLI (44), automation (including 23 control-channel tests) and app tests pass; complete local `cargo xtask ci` passes (Windows): fmt, clippy `-D warnings`, the WASM check, knowledge pack, 54 bilingual documents, the layer check of 22 packages and the asset check; external-kernel/specific GPU ignored tests were not enabled.

### Limitations

- `kernel.trajectory` still fails as a whole on any coverage gap instead of splitting; body trajectories still need the body placed at the epoch; a breadth-first search taking another route when one edge does not cover the time is untested; the access preflight against a chain-limited host is untested.
- P1b items that still need owner decisions: the `object.state` policy for SPK satellites; the unverified-SPK policy; analytic bodies under a kernel parent; whether zero EOP should be refused. Ready to continue: `body.set` still accepts 3 of the 32 bodies; the GUI export draws hidden objects, trajectory hosts differ per entry, the element-track refusal is duplicated, and the CLI `render` uses minute 0.

## [0.1.87] - 2026-12-15

### Changes

- Plan stage P1b (explicit sources, no silent fallback): six entries assembled their render scene inputs by hand and disagreed. The GUI 3D/Orbit2d view and the 2D map each had a copy; the GUI PNG export mixed a freshly read `scene_states()` with the view's cached body trajectories, which could belong to another epoch; the control-channel screenshot had its own copy because the orbit-data rule lived in the GUI layer; the CLI `render` left out the list of bodies a loaded SPK describes but cannot place. `SceneOptions` also had two defaults: the derived `Default` turned label avoidance off, `new()` turned it on.
- scenario: a new plain data struct `SceneInputs` (kernel body positions, unplaceable bodies, ET, body trajectories, orbit periods, GM sources).
- render: `SceneOptions::default()` equals `new()` (label avoidance on); new `SceneOptions::from_inputs`, with a DEBUG trace `render::scene_options_from_inputs` that records counts only.
- engine: new `Engine::scene_orbit_inputs` (moved from the GUI layer: the mission snapshot's periods and GM sources, or TLE periods only and no GM sources without one; trace `engine::scene_orbit_inputs` records the source class and counts) and `Engine::scene_inputs` (one `scene_states()` call, the orbit data and, when kernel bodies exist, trajectories sampled about the given hosts; trace `engine::scene_inputs` records the GM source class, host count, kernel generation, TAI epoch and counts or an error class).
- Callers: the CLI `render` and the control-channel screenshot use `scene_inputs` + `from_inputs` (the control channel still samples trajectories with the lock released and keeps its before/after check); the headless screenshot goes through `universe_scene_options_with_tracks`, which with `universe_scene_options` is now only a traced wrapper over that pair. The GUI 3D/Orbit2d views, 2D map and PNG export build their options from the new `view_scene_inputs` (the view's cached inputs plus `scene_orbit_inputs`); the export first refreshes the view cache for the current epoch, then writes after the new `scene_inputs_gate` (current/kernel_error/stale), and no longer reads scene states on its own. New DEBUG traces `ui::view_scene_inputs` and `ui::scene_inputs_gate`.

### Migration

- Commands, the control protocol and project files are unchanged. The CLI `render` now hides bodies a kernel describes but cannot place, like the GUI and the screenshots. The GUI PNG export uses the same body trajectories and positions as the view it exports; when the kernel refresh fails the export reports that error.

### Validation

- 1 new render test: `default()` equals `new()` with label avoidance on; `from_inputs` keeps every input and the trace records counts only.
- 2 new engine tests: with synthetic SPKs (Earth-Moon barycentre, Earth, Moon, and Titan without a chain to the solar-system barycentre) the positions, unplaceable list and ET of `scene_inputs` equal `scene_states()`, trajectories are sampled only about the given hosts and equal `scene_body_trajectories`, an empty host list samples none and an unknown host is an error; without kernels there are no positions or trajectories, without a snapshot only TLE periods and no GM sources, with one exactly the snapshot's periods and GM sources, and without a scenario NoScenario; both traces record source classes, counts and the error class in order, without names or paths.
- 1 new automation test: a control-channel screenshot emits exactly one `engine::scene_inputs` record with GM source snapshot, 0 hosts and the snapshot's period count, and goes through `from_inputs`.
- 2 new ui-egui tests: one checks that the view inputs carry every cached input (positions, unplaceable list, ET, trajectories, TLE-only periods) and so do the map options; in the other, before a refresh the gate is stale; after it the view inputs and the map options equal `scene_states()`; after time moves the cache is stale, the export refreshes it and writes, producing one current gate record and one view-input record and no `ui::universe_scene_options` call; a failed refresh makes the gate kernel_error. The existing export test now checks the export's view-input records.
- Mutation check (13 mutations, each making the tests fail; they pass after restoring, with nothing left in the source: `from_inputs` dropping the unplaceable list; the default turning label avoidance off; `scene_orbit_inputs` ignoring the snapshot; its trace classes swapped; `scene_inputs` sampling no host trajectories; `scene_inputs` dropping the unplaceable list; the gate skipping the epoch check; the gate classes swapped; the export not refreshing the cache first; the export reading scene states on its own again; the view inputs dropping the trajectories; the view inputs dropping the unplaceable list; the control-channel screenshot not using the mission snapshot. In the first round the two view-input mutations survived (both are empty in the fixture); the new `view_scene_inputs_carry_every_cached_input` catches them).
- engine (178 tests, 5 ignored), ui-egui (111 tests, 1 ignored), render (81 tests, 5 ignored), CLI (44), automation (including 23 control-channel tests), scenario and app tests pass; the first full CI run found two clippy errors, inconsistent digit grouping in the new render test and `unwrap` in the new automation test module, both fixed; complete local `cargo xtask ci` passes (Windows): fmt, clippy `-D warnings`, the WASM check, knowledge pack, 54 bilingual documents, the layer check of 22 packages and the asset check; external-kernel/specific GPU ignored tests were not enabled.

### Limitations

- The CLI `render` still draws the fixed sample scenario at minute 0, with no refusal checks or analytic labels and no body trajectories; its change has no test of its own (`render_writes_a_png` still passes).
- The GUI export still draws objects hidden in the view; the trajectory hosts still differ per entry (Earth and the Sun for the control channel, the focus and its parent for the headless screenshot, the central body for the GUI); the refusal for a missing element track is duplicated in the app and automation.
- Audit-confirmed P1b items that still need owner decisions: the `object.state` policy for SPK satellites; the unverified-SPK policy; analytic bodies under a kernel parent; whether zero EOP should be refused. Ready to continue: a coverage-window test for a multi-edge natural-satellite chain; `body.set` still accepts 3 of the 32 bodies.

## [0.1.86] - 2026-12-14

### Changes

- Plan stage P1b (explicit sources, no silent fallback): the GUI canvas, sidebar and PNG export use a background-verified GM snapshot and refuse element satellites until it is ready, but the access and report panels call `Engine::mission_snapshot()` through `access.compute`, `report.generate` and `report.chart`, which re-read every bound PCK synchronously on the UI thread. So the access panel could return windows for a satellite the canvas called unavailable, and after a PCK file changed the canvas kept drawing while access failed. `Engine::verified_gm` was a third GM view, refreshed only on load, bind, undo and redo, and `scenario.info` reported binding status from it, which could disagree with what states resolved.
- engine: a new `GmSnapshotPolicy` (`Synchronous` by default, or `Published`) and one resolver, `current_gm`. Headless sessions (CLI, MCP, the headless screenshot) still verify synchronously for each operation. A GUI session, switched with `enable_published_gm`, uses only the background result given to `publish_gm_validation`; while none is published or its key no longer matches the scenario (stale), element satellites are refused with "pending background PCK verification" and TLE satellites are unaffected; `clear_published_gm` withdraws it. `mission_snapshot()` and `scenario.info` both take GM from `current_gm`; `verified_gm` and `refresh_gm_bindings` are removed.
- ui-egui: `GmValidationCache::update` takes `&mut Engine`, publishes an accepted background result to the engine and withdraws it when the cache clears, is re-verified or its key changes. The app enables the published policy before it starts the control channel, and `StkApp::new` enables it too, so the canvas, panels and an in-process control channel share one snapshot and the UI thread no longer reads PCK files.
- New DEBUG trace `engine::gm_snapshot`: binding count in; the source class (synchronous/published/pending/stale) and the number of verified bindings out. No paths, object names or GM values.

### Migration

- The text of `gmBindings[].status` in `scenario.info` changes: verified is "content matched; user-supplied source; revalidated before use" (without the "last check: " prefix); a failure is "unverified: <reason>" (was "last check: <reason>"); inside the GUI process before background verification finishes it is "pending background PCK verification". Scripts that match the prefix need updating.
- Inside the GUI app process (including its control channel), state, access and report commands for element satellites return the pending error until background PCK verification completes; the headless CLI and MCP are unchanged. Project files and numerical results are unchanged.

### Validation

- 2 new engine tests: in the default synchronous session an element satellite's state and orbit report succeed and the status is matched; with the published policy and nothing published, the element state and report are refused as pending, TLE state and access work, and the status is pending; after publishing, the state matches the synchronous result within 1e-9 km and still resolves after the PCK file is deleted, while a synchronous session fails; a scenario edit makes the result stale and refused again, republishing restores it and withdrawing refuses it; the trace records synchronous/pending/published/stale with verified counts 1/0/1/0 in order, without paths, names or GM values.
- 1 new ui-egui test: after `StkApp::new` the element state and report commands are refused as pending while TLE works; once the real background verification completes, the command result matches synchronous verification within 1e-9 km and the report is generated; re-verifying (the next update after `invalidate`) withdraws the result. The existing binding-status assertions still pass with the new text.
- Mutation check (10 mutations, each making the tests fail; they pass after restoring, with nothing left in the source): falling back to synchronous verification when nothing is published; ignoring the stale key check; publish doing nothing; withdraw doing nothing; the trace classes swapped; the verified count inverted; the status always matched; the GUI never enabling the published policy; the GUI not publishing an accepted result; a key change not withdrawing it.
- engine (176 tests, 5 ignored), ui-egui (109 tests, 1 ignored), CLI (44), automation (23 control-channel tests), render and app tests pass; the first full CI run found clippy `type_complexity` on the return type of `current_gm`, fixed with a type alias; complete local `cargo xtask ci` passes (Windows): fmt, clippy `-D warnings`, the WASM check, knowledge pack, 54 bilingual documents, the layer check of 22 packages and the asset check; external-kernel/specific GPU ignored tests were not enabled.

### Limitations

- A published result goes stale only by the scenario key: if a PCK file changes after verification while the scenario does not, the GUI keeps using the verified values until it is re-verified in the kernels panel. This matches the canvas's earlier behaviour.
- The app enabling the policy before it starts the control channel is not covered by a test: it is in the binary's `main`; `StkApp::new` enabling it is tested.
- The WASM GUI has no background verification, so element satellites stay refused there (as before).
- Audit-confirmed P1b items left for later: `object.state` answering SPK satellites unlike the other entries (a common policy needs an owner decision); inconsistent unverified-SPK policy (owner decision); each screenshot/export entry assembling its own scene inputs; a coverage-window test for a multi-edge natural-satellite chain.
- Analytic bodies under a kernel parent stay hidden and whether zero EOP should be refused both need owner decisions; `body.set` still accepts 3 of the 32 bodies.

## [0.1.85] - 2026-12-14

### Changes

- Plan stage P1b (explicit sources, no silent fallback): without EOP, Earth-rotation calculations (Earth-fixed states and ground objects in `scenario`, the engine's body-fixed and geocentric element states, the 2D map) use UT1-UTC = 0 and no polar motion. The GUI status line says so, but state, access and report results did not, so a script could not tell whether the numbers used real EOP.
- The new `engine::eop_source` gives the EOP policy in one place: `provided` when EOP is set, `zero_default` otherwise. Replies of `satellite.state`, `object.state` (including the SPK branch), `object.subpoint`, `access.compute`, `report.generate` and `report.chart` gain `eopSource`. Calculations, refusals, project files and `scenario.info` are unchanged.
- New DEBUG trace `engine::eop_source`: records only whether EOP is set and the class, never EOP values, object names or paths.

### Migration

- Replies gain the field `eopSource` only; other fields and error codes are unchanged.

### Validation

- 2 new engine tests: in the sample scenario without EOP all six replies say `zero_default`, and after `eop.set` all say `provided`; a ground station's ICRF position and the ISS's ECEF position move by more than 1 m between the two, so the policy the field names really affects the results; the trace records unset/set and the matching class in order, without EOP values or names. The existing SPK state test also checks `eopSource` on the SPK branch.
- Mutation check (9 mutations, each making the tests fail; they pass after restoring, with nothing left in the source): the classes swapped; the trace recording the wrong set/unset input; `eopSource` dropped from `satellite.state`, the SPK and mission branches of `object.state`, `object.subpoint`, `access.compute`, `report.generate` and `report.chart` in turn.
- engine (174 tests, 5 ignored), CLI (44), automation (23 control-channel tests), render, ui-egui and app tests pass; `cargo clippy -p stkcraft-engine --all-targets -D warnings` is clean; complete local `cargo xtask ci` passes (Windows): fmt, clippy `-D warnings`, the WASM check, knowledge pack, 54 bilingual documents, the layer check of 22 packages and the asset check; external-kernel/specific GPU ignored tests were not enabled.

### Limitations

- Zero EOP stays the default policy; refusing instead needs an owner decision. The 2D map, 3D scenes and PNG exports still show the EOP state only in the GUI status line. The `propagate.track` reply is an array, so adding the field would change its shape; it is left out for now.
- Audit-confirmed P1b items left for later: `object.state` answering SPK satellites unlike the other entries (a common policy needs an owner decision); the GUI access/report panels using a different GM snapshot than the canvas, with `Engine::verified_gm` as a third GM view; inconsistent unverified-SPK policy; each screenshot/export entry assembling its own scene inputs; a coverage-window test for a multi-edge natural-satellite chain.
- Analytic bodies under a kernel parent stay hidden (needs an owner policy decision); `body.set` still accepts 3 of the 32 bodies.

## [0.1.84] - 2026-12-14

### Changes

- Plan stage P1b (explicit sources, no silent fallback): the 2D map draws its day/night terminator from the Sun position given by the host resolver, but `mission_host_position` drops the source and the map received no kernel scene inputs. With SPKs that place Earth and the Moon but not the Sun, the 3D/Orbit2d views and their exports labelled the analytic Sun and the 2D map did not; a failed coordinate transform was also reduced to a generic note.
- render: `Scene` gains `analytic_bodies` (the same meaning as `WorldSnapshot::analytic_body_ids`). `build_map_with_options` decides the Sun's source from the scene inputs (`map_sun_source`: kernel / kernel_unavailable / analytic / analytic_only), the same rule as 3D and as the engine host resolver's coverage rule, and lists `sun` when the terminator is drawn from an analytic Sun. A failed Sun direction transform keeps its error text in the note.
- ui-egui: the interactive map's scene options come from the new `map_scene_options`, with the same SPICE body positions, kernel-unavailable list and ET as the 3D view, and the map notes start with the existing localized "analytic ephemeris (accuracy unverified)" label. The map PNG export adds the same label, and its trace's `analytic_bodies` is now the map's own list instead of the 3D world's. No new UI text.
- New DEBUG trace `render::map_sun`: scenario TAI epoch in; the Sun source class, whether the Sun state resolved, whether the terminator was drawn and the EOP class (provided/zero_default) out. No object names, paths or error texts. Recording the EOP class makes the zero-EOP fallback visible in DEBUG; a user-facing label is still pending.

### Migration

- None. render's `Scene` gains a field; commands, the protocol and project files are unchanged.

### Validation

- 1 new render test: the Sun beside kernel Earth and Moon is listed; a kernel Sun or a scene without kernel bodies is not; a Sun that is kernel-described without a chain, with a failing host resolver, draws no terminator, is not listed and gives "Sun state unavailable"; the trace records the four source classes, whether the terminator was drawn and the EOP class, without names or error text.
- 1 new engine test (an independent check of the rule's premise): with only the Earth-Moon barycentre, Earth and Moon SPKs, the scene positions have no Sun and the host resolver reports an analytic Sun about 1 au away; after loading a Sun-SSB edge, the scene and the resolver both give the kernel Sun, matching a sum by hand rotated with the frame bias.
- 1 new ui-egui test: with synthetic SPKs (barycentre, Earth, Moon) the interactive map options carry the same positions, unavailable list and ET as `scene_states`; the map PNG export succeeds with trace `analytic_bodies` `["sun"]`, and an empty list without kernels; the trace holds no paths or names.
- Mutation check (7 mutations, each making the tests fail; they pass after restoring, with nothing left in the source): labelling the Sun without kernel bodies; labelling a kernel Sun; treating kernel-described-without-chain as analytic; the interactive map options dropping the SPICE positions; the map export keeping the 3D world list; the trace EOP classes swapped; never listing the Sun.
- engine (172 tests, 5 ignored), render (80 tests, 5 ignored), ui-egui (108 tests, 1 ignored), automation, CLI and app tests pass; `cargo clippy -p stkcraft-render -p stkcraft-ui-egui -p stkcraft-engine --all-targets -D warnings` is clean; complete local `cargo xtask ci` passes (Windows): fmt, clippy `-D warnings`, the WASM check, knowledge pack, 54 bilingual documents, the layer check of 22 packages and the asset check; external-kernel/specific GPU ignored tests were not enabled.

### Limitations

- Keeping the error text of a failed Sun direction transform is untested: the public inputs cannot make the transform fail.
- Audit-confirmed P1b items left for later: a missing EOP silently treated as zero EOP (user-facing label); `object.state` answering SPK satellites unlike the other entries (a common policy needs an owner decision); the GUI access/report panels using a different GM snapshot than the canvas, with `Engine::verified_gm` as a third GM view; inconsistent unverified-SPK policy; each screenshot/export entry assembling its own scene inputs; a coverage-window test for a multi-edge natural-satellite chain.
- Analytic bodies under a kernel parent stay hidden (needs an owner policy decision); `body.set` still accepts 3 of the 32 bodies.

## [0.1.83] - 2026-12-14

### Changes

- Plan stage P1b (GUI/PNG and the control channel consume the same state with its source named): since 0.1.78 the GUI export labels bodies drawn from the analytic ephemeris beside kernel bodies, while the control-channel `ui.screenshot` drew the same bodies but replied only `path`/`width`/`height`, and the 3D raster carries no text, so a script could not tell which bodies in its PNG were analytic. A successful reply now adds `analyticBodies` (the catalog ids from `WorldSnapshot::analytic_body_ids`; empty when no kernel body is present, the same rule as the GUI label).
- The screenshot compares the epoch, kernel generation and scene revision before and after sampling trajectories with the engine lock released. The check was inline and untested; it is now `ensure_screenshot_inputs_unchanged` (`ScreenshotInputs`), with the same error text.
- New DEBUG trace `automation::screenshot`: pixel size, scenario TAI epoch and kernel generation in; the outcome class (written/no_scenario/refused_spk/scene_error/inputs_changed/refused_notice/refused_elements/io_error/render_error) and the analytic catalog ids out. The output path, object names and error texts are never recorded. automation gains a dependency on the L0 `stkcraft-trace` crate.
- Refusals, written files and images are unchanged.
- Docs: the control-protocol `ui.screenshot` row now lists the actual parameters and outputs (the `bytes` listed before was never returned).

### Migration

- The control-channel reply gains the field `analyticBodies` only; error codes and the other fields are unchanged.

### Validation

- 3 new automation tests: with synthetic SPKs (Earth-Moon barycentre about the SSB, Earth and Moon about the barycentre) the screenshot writes a PNG, `analyticBodies` contains the Sun and Mars but not Earth or the Moon, the trace records written, the same catalog ids, the TAI epoch and the kernel generation without paths or object names, and the `dispatch` reply carries the same list; with only the Earth chain loaded the Moon is an analytic child under a kernel parent, so the screenshot is refused without writing, traced as refused_notice, and no scenario is traced as no_scenario; the check passes identical inputs and refuses any change of epoch, kernel generation or scene revision in both directions. The control-channel test checks that `analyticBodies` is an empty array without kernels.
- Mutation check (7 mutations, each making the tests fail; they pass after restoring, with nothing left in the source): the reply dropping `analyticBodies`; an always-empty list; the check ignoring the epoch; ignoring the kernel generation; ignoring the scene revision; the trace recording the output path; a refusal traced as written.
- automation (9 unit and 23 control-channel tests), engine, render, ui-egui, CLI and app tests pass; `cargo clippy -p stkcraft-automation --all-targets -D warnings` is clean; complete local `cargo xtask ci` passes (Windows): fmt, clippy `-D warnings`, the WASM check, knowledge pack, 54 bilingual documents, the layer check of 22 packages and the asset check; external-kernel/specific GPU ignored tests were not enabled.

### Limitations

- Audit-confirmed P1b items left for later: labelling an analytic Sun on the 2D map; `object.state` answering SPK satellites unlike the other entries (a common policy needs an owner decision); the GUI access/report panels using a different GM snapshot than the canvas, with `Engine::verified_gm` as a third GM view; inconsistent unverified-SPK policy; a missing EOP silently treated as zero EOP; each screenshot/export entry assembling its own scene inputs; a coverage-window test for a multi-edge natural-satellite chain.
- Analytic bodies under a kernel parent stay hidden and make the screenshot refuse (needs an owner policy decision); `body.set` still accepts 3 of the 32 bodies.

## [0.1.82] - 2026-12-14

### Changes

- Plan stage P1b (one state source, no silent fallback): scene orbit periods and GM sources had a second, implicit source. The public `Engine::mission_orbit_periods` computed periods with an empty GM map (element satellites were dropped silently through `.ok()`), and `Engine::mission_orbit_gm_bindings` was always empty. `universe_scene_options` always filled the scene from them, the GUI canvas fell back to them when no verified snapshot existed, and the export and headless screenshot relied on overwriting them afterwards. A read-only audit (three sweeps plus a line-by-line verification) confirmed this.
- Both empty-GM methods are removed. The new `Engine::interactive_orbit_periods` names the GM-independent rule shared with `interactive_mission_state`: TLE satellites have a period; element and SPK satellites are excluded by orbit-source kind instead of by a swallowed error.
- ui-egui: `universe_scene_options(engine: &Engine, selected, mission)` and `universe_scene_options_with_tracks` take the verified snapshot. The new `orbit_scene_inputs` is the only origin: the snapshot's periods and GM sources when there is one, otherwise the TLE rule above with no GM sources. Both canvas sites, the PNG export and `stkcraft --screenshot` use it and their overrides are deleted; `export_options` no longer takes a snapshot. Images, labels and refusals are unchanged.
- New DEBUG traces `engine::interactive_orbit_periods` (satellite count and time scale; TLE period, excluded element/SPK and invalid period counts) and `ui::universe_scene_options` (GM source class verified/none, whether a scenario is loaded, kernel generation and scenario TAI epoch; body, kernel-unavailable, period and GM source counts or an error class). Only counts are recorded, never object names or paths.

### Migration

- Internal Rust API only: `Engine::mission_orbit_periods` becomes `interactive_orbit_periods`, `Engine::mission_orbit_gm_bindings` is removed, and `universe_scene_options`/`universe_scene_options_with_tracks` take `&Engine` and `Option<&MissionSnapshot>`. Commands, the control protocol and project files are unchanged.

### Validation

- 2 new engine tests: TLE periods match an independent 1440/mean-motion value (1e-9 min), and element, SPK and unbound element satellites have no interactive period; in the verified snapshot the element period equals 2π·sqrt(a³/GM)/60 computed independently with the PCK GM (1e-9), TLE periods are the same on both sides, and only the bound element satellite has a GM source; the trace records counts only.
- 2 new ui-egui tests: without a snapshot the periods equal the TLE rule and the GM sources are empty, with one they equal the snapshot exactly, with no scenario they are the defaults, and the trace records none/verified without names or paths; before verification the view has the TLE track but no element track, and after the validation result is published it has both. The existing export test (export state within 1e-9 of the snapshot) passes with the new signature.
- Mutation check (7 mutations, each finally making the tests fail; they pass after restoring, with nothing left in the source): the no-snapshot path using a synchronously verified snapshot; the no-snapshot path dropping TLE periods; the interactive rule including element satellites; the snapshot path ignoring its GM sources; the trace GM source labels swapped; the canvas using its own empty maps; the export not passing its snapshot. In the first run the last one was not detected (the export test only checked that a file was written); the verified export test now also asserts the export scene-option trace (verified, 1 GM source, 3 periods), and the rerun detected it.
- engine (171 tests, 5 ignored), ui-egui (107 tests, 1 ignored), automation, CLI and app tests pass; complete local `cargo xtask ci` passes (Windows): fmt, clippy `-D warnings`, the WASM check, knowledge pack, 54 bilingual documents, the layer check of 22 packages and the asset check; external-kernel/specific GPU ignored tests were not enabled.

### Limitations

- Audit-confirmed P1b items left for later: the analytic body list in the screenshot reply; labelling an analytic Sun on the 2D map (needs a host-position path that keeps its source); a test of the automation screenshot invalidation guard; `object.state` answering SPK satellites unlike the other entries (a common policy needs an owner decision); the GUI access/report panels using a different GM snapshot than the canvas, with `Engine::verified_gm` as a third GM view; inconsistent unverified-SPK policy; a missing EOP silently treated as zero EOP; each screenshot/export entry assembling its own scene inputs.
- Analytic bodies under a kernel parent stay hidden (needs an owner policy decision); `body.set` still accepts 3 of the 32 bodies.

## [0.1.81] - 2026-12-14

### Changes

- Plan stage P1a (owner, focus and origin separate and explicit): `object.create.satellite`, `object.create.facility` and `object.create.target` silently put an object on Earth when neither `body` nor `parentBody` was given (`unwrap_or(BodyId::Earth)` in `object_body_param`), and the default was untraced. An explicit owner is now required; without one the command fails with "body: explicit dynamical owner required (for example \"earth\")" and the scenario, object count and undo history are unchanged. This matches the existing rules that project files require `body` and that UI creation always passes it. The unknown, unsupported and conflicting owner messages are unchanged.
- The separate owner check for element and SPK satellites is folded into the general refusal; TLE satellites still require an Earth owner ("TLE requires Earth host"). `satellite.set` parses an owner only when `body` is given and is unaffected.
- The MCP tools `object.create.satellite` and `object.create.facility` gain a `body` string in their input schema, listed in `required`.
- New DEBUG trace `engine::object_body_param`: records only whether `body` and `parentBody` were present and the owner NAIF id or the refusal class (missing/not_string/unknown/unsupported/conflict), never the input text.

### Migration

- Scripts, control-channel clients and MCP calls that omitted `body` must add `"body":"earth"` (or `parentBody`); results are exactly what the old default gave. Saved project files are unaffected.

### Validation

- New engine tests `owner_required_tests` (4): each create command without an owner fails and leaves the project bytes, object count and undo length unchanged; `body` or `parentBody` alone gives NAIF 399; conflicting owners fail; a Mars facility gets a Mars owner; TLE with Mars is still refused; an SPK satellite without an owner gets the general refusal; the trace records 399 on success and the missing/unknown/conflict/not_string refusal classes without the input text. New CLI test: MCP `tools/list` requires `body` for both tools, and a `tools/call` without `body` returns -32603 and creates nothing.
- Fixtures: 62 create calls now pass `"body": "earth"` explicitly (60 by script, 2 by hand); the existing error-path tests still fail for their original reasons.
- Mutation check (6 mutations, each making the tests fail; they pass after restoring, with nothing left in the source): the Earth default restored; `parentBody` ignored; facility creation hard-coding Earth; the trace recording the raw `body` text; a missing owner recorded as unknown; `body` dropped from the MCP facility schema `required` list.
- engine (169 tests, 5 ignored), CLI (44), automation, render and ui-egui (105, 1 ignored) tests pass; complete local `cargo xtask ci` passes (Windows): fmt, clippy `-D warnings`, the WASM check, knowledge pack, 54 bilingual documents, the layer check of 22 packages and the asset check; external-kernel/specific GPU ignored tests were not enabled.

### Limitations

- The knowledge pack sets `requiredParams` for no engine command, so `body` being required shows only in command behaviour, the MCP schema and the docs.
- `body.set` still accepts 3 of the 32 bodies (widening it needs a project-file schema policy). The generic `object.create` (`type`/`props`) example shape in the docs is not an engine command id and is left unchanged.
- P1b tails: `universe_scene_options` still provides empty-GM defaults; an analytic Sun on the 2D map is not separately labelled; the automation screenshot reply does not return the analytic body list.

## [0.1.80] - 2026-12-14

### Changes

- Plan stage P1a (unique identities, no parallel string tables; gap G06): `render::CentralBody` had three hand-written string tables (`as_str`, `engine_code`/`body_id` and `from_id`, about 140 lines) duplicating `BodyId::name()`, `body_slug` and the body catalogue ids, kept consistent only by one test. Display names now come from `BodyId::name()`, lowercase ids from the catalogue by NAIF id through the untraced `catalog_id_for_naif`, and `from_id` resolves an exact catalogue id with `BodyCatalog::get` and maps it to the typed body. The three tables are deleted; the typed mapping to `BodyId` is the only hand-written table left.
- Behaviour is unchanged: the 32 names and ids are byte-identical and the UI order and default are kept; `from_id` stays case-sensitive without trimming, and catalogue-only bodies such as Phoebe still give none. The per-frame getters do not use the traced catalogue lookups, so they cannot exhaust the trace record budget.
- New DEBUG trace `render::CentralBody::from_id` (the parse boundary of the `--body` argument and the palette `view.focus.<id>` suffix): only the resolved NAIF id or null is recorded, never the input text.

### Validation

- The render consistency test is extended: the names and ids of all 32 variants match a byte-for-byte golden table kept in the test and equal `BodyId::name()`, `body_slug` and the catalogue id, and `from_id` round-trips; exactly 32 catalogue rows are accepted; `phoebe`, `amalthea`, `Earth`, `EARTH`, leading or trailing spaces and the empty string are rejected. 1 new render trace test: accepted and rejected parses are recorded without the input text. The existing ui-egui tests needed no change.
- Mutation check (6 mutations, each making the tests fail; they pass after restoring, with nothing left in the source): names as lowercase ids; ids as title-case names; case-insensitive `from_id`; `from_id` accepting catalogue-only bodies; the catalogue lookup always returning the first row; the trace recording the input text.
- render (79 tests, 5 ignored), ui-egui (105 tests, 1 ignored), engine and automation tests pass; `cargo clippy --workspace --all-targets -D warnings` is clean.
- Complete local `cargo xtask ci` passes (Windows): WASM, knowledge pack, 54 bilingual documents and the layer check of 22 packages; external-kernel/specific GPU ignored tests were not enabled.

### Limitations

- P1a items awaiting an owner decision: the owner defaults to Earth when no body is given (making it required changes a public command contract); `body.set` accepts 3 of the 32 bodies (widening it needs a project-file schema policy).
- The string `render::CentralBody::body_id()` still shares its name with the typed `body_id()`; a rename is left for later.
- P1b tails: `universe_scene_options` still provides empty-GM defaults (both production callers override them from a snapshot); an analytic Sun on the 2D map is not separately labelled; the automation screenshot reply does not return the analytic body list.

## [0.1.79] - 2026-12-14

### Changes

- Plan stage P1b (same object/TAI/frame/origin gives the same input across entry points): the mission state service accepted element satellites only in ICRF and refused every other frame with "element states require finite time and ICRF frame". Even with a verified GM, `object.state` in `ecef`, `itrf`, `teme` and other frames failed although `bodyfixed` gave the same ITRF position through another entry point, and access, which resolves states in ECEF, could not use element satellites.
- Earth-owned element satellites now answer in every geocentric frame. The existing composition (verified GM, Kepler state plus host state, now `element_icrf_state_with_gm`) gives the ICRF state; the position is rotated with `frames::transform` and the velocity is a 1 s TAI central difference in the target frame, the convention `Scenario::object_state_in_origin` uses for TLE and ground objects. ICRF and `bodyfixed` results are unchanged.
- Element satellites owned by other bodies stay ICRF-only ("non-Earth objects support only the ICRF frame", the scenario rule); TDB elements, an unverified GM, non-finite times and `ned`/`enu`, which need an observer, stay refused.
- New DEBUG trace `engine::element_frame_state` (frame, minutes, time scale, owner NAIF id; position and velocity, or an error class), without object names.

### Validation

- 4 new engine tests: in seven geocentric frames the position equals the ICRF mission state put through the same transform and the velocity equals the central difference of the transformed positions (1e-9), with the radius preserved; `object.state` in `ecef` matches `bodyfixed` in position and velocity, and `object.subpoint` equals the geodetic coordinates of the ECEF position; a one-day access from a facility to the element satellite has windows, and the elevation at each window midpoint and each gap midpoint, computed independently from the geodetic normal, is respectively above and below the 10 degree constraint; a Mars element satellite in ECEF gets an explicit error, `ned`, NaN and an unverified GM are refused, and the trace has success and failure records with no object names or paths.
- Mutation check (5 mutations, each making the new tests fail; they pass after restoring, with nothing left in the source): the position not rotated; the velocity as the rotated inertial velocity instead of the central difference; the Earth-owner check dropped; ICRF-only restored; a wrong frame traced.
- engine, access, render, automation and ui-egui tests pass and the existing tests needed no change; `cargo clippy --workspace --all-targets -D warnings` is clean.
- Complete local `cargo xtask ci` passes (Windows): WASM, knowledge pack, 54 bilingual documents and the layer check of 22 packages; external-kernel/specific GPU ignored tests were not enabled.

### Limitations

- The 2D map ground track of element satellites is resolved through the same ECEF mission state, but has no dedicated UI test.
- `universe_scene_options` still provides empty-GM orbit period and GM source defaults (both production callers override them from a mission snapshot); an analytic Sun on the 2D map is not separately labelled; the automation screenshot reply does not return the analytic body list; analytic bodies under a kernel parent remain hidden.
- Element satellites owned by other bodies have only ICRF and `bodyfixed` states.
- P1a leftovers: the owner defaults to Earth when no body is given; `body.set` accepts 3 of the 32 bodies the UI offers; `render::CentralBody` keeps its own string tables.

## [0.1.78] - 2026-12-14

### Changes

- Plan stage P1b (one state service, explicit sources, no silent fallback): scene bodies in render silently fell back to the analytic ephemeris whenever no kernel position was supplied. With an SPK loaded, an uncovered Sun and planets were drawn analytically next to kernel bodies with no label, and a body that a loaded SPK describes but cannot place at the current epoch (for example Mars outside its coverage) was drawn analytically although the engine host resolver refuses it.
- Engine: `scene_states` applies the host resolver's coverage rule (shared `kernel_described_coverage`) and lists kernel-described bodies without a chain to Earth in the new `SceneStates::kernel_unavailable`; the `scene` diagnostics event records the list and includes it in its dedup signature.
- Render: those bodies, and their descendants up to Earth, are no longer drawn analytically; they are hidden with the new structured notice `SceneNotice::KernelStateUnavailable` (the hidden body and the kernel body that decided it). Bodies that no SPK describes keep their analytic position, as the user decided: `WorldSnapshot::analytic_body_ids` lists them, the 3D and 2D views label them "Analytic ephemeris, accuracy unverified", the Orbit2d export draws the label, the 3D export appends it to the status line, and they do not block export. Earth, the exact geocentric origin, is never labelled. The all-analytic scene without kernels is unchanged.
- Unchanged rule: an analytic body under a kernel parent is still hidden with `IncompatibleAnalyticBody` and still blocks export.
- The automation screenshot and the GUI export refuse the new notice; `record_screenshot_refusal` and `record_visualization` record a reason code. The sidebar body tree shows "kernel state unavailable" for such bodies. Four new UI strings are present in all 8 language catalogs.
- New DEBUG trace `render::scene_bodies` (scene TAI epoch; counts and catalog ids of kernel, analytic, Earth-origin, hidden and omitted bodies); `ui::export_png_to` gains `analytic_bodies`. Only catalog ids are recorded, never object names.

### Validation

- 3 new render tests: beside a kernel Earth and Moon, the Sun, Mars and Jupiter keep their analytic positions and are listed while Earth and the Moon are not, and the all-analytic list is empty; with Mars kernel-unavailable, Mars and Phobos are hidden and point to Mars, with the notice present in the world, 2D and 3D, and with the Sun unavailable the planets are hidden while Earth and the Moon stay; trace counts.
- 1 new engine test: a Mars SPK outside its coverage window puts only Mars in `kernel_unavailable`, the host resolver also refuses it, Mars is a kernel state again inside the window, and undescribed bodies are not listed.
- 1 new automation test (the screenshot refuses the new notice and accepts a labelled analytic scene) and 1 new ui-egui test (status-line order, caps and the Chinese label); the SPICE refresh test also compares `kernel_unavailable`; the catalog test includes the new keys.
- Mutation check (9 mutations, all finally making tests fail; they pass after restoring, with nothing left in the source): render ignores the kernel-unavailable set; the ancestor walk checks only the body itself; the walk passes Earth; the engine drops the coverage check; the analytic list is always empty; the analytic list includes Earth; the screenshot accepts the new notice; the trace reports a wrong kernel count; the UI drops the analytic label. In the first run, "walk passes Earth" and "analytic list includes Earth" survived because the tests used a kernel Earth; tests with an analytic Earth were added and both were then caught.
- engine (161 tests, 5 ignored), render (78 tests, 5 ignored), automation and ui-egui (105 tests, 1 ignored) tests pass; `cargo clippy --workspace --all-targets -D warnings` is clean.
- Complete local `cargo xtask ci` passes (Windows): WASM, knowledge pack, 54 bilingual documents and the layer check of 22 packages; external-kernel/specific GPU ignored tests were not enabled.

### Limitations

- The 2D map does not use the scene body list: its Sun direction comes from the host resolver, which already refuses kernel-described uncovered hosts, and an analytic Sun is not separately labelled on the map.
- The automation screenshot reply does not return the analytic body list; the 3D raster itself draws no text.
- Analytic bodies under a kernel parent remain hidden; `universe_scene_options` still uses an empty GM map for its other callers; element satellites are still refused in `ecef`/`itrf`.
- P1a leftovers: the owner defaults to Earth when no body is given; `body.set` accepts 3 of the 32 bodies the UI offers; `render::CentralBody` keeps its own string tables.

## [0.1.77] - 2026-12-14

### Changes

- Plan stage P1b (same object/TAI/frame/origin gives the same input in the CLI, control channel, GUI/PNG, reports and access): the GUI scene PNG export (`StkApp::export_png_to`, which lives in the report panel file and was called "the GUI report PNG export" in earlier limitations) refused every scenario containing an element satellite, even after its GM had been verified in the background and the orbit was on screen. It resolved states with `interactive_mission_state`, which uses an empty GM map, and took orbit periods and GM sources from `universe_scene_options`, also with an empty GM map, so the export and the view read different state sources.
- The export and the interactive views now share the mission snapshot from `GmValidationCache::mission` (no result, stale, or verified); the canvas, map and sidebar call the same entry point with unchanged behaviour. With a current snapshot the export resolves states and takes orbit periods and GM sources from it. Every element satellite, and every sensor on one, is first resolved from the snapshot, and any failure refuses the export with the existing message (no new translations) instead of letting the object silently disappear from the image. Without a snapshot, or with a stale one, the export is still refused and nothing is written. SPK satellites remain refused.
- The report preview, the TXT/CSV save and the chart export go through the `report.generate`/`report.chart` commands, which already used the mission snapshot, and are unchanged.
- New DEBUG trace `ui::export_png_to` (view, pixel size, GM source class none/stale/verified, element satellite count, scenario TAI epoch and kernel generation; an outcome class), with no export path, object names or error text. New `Engine::debug_trace_scope` lets UI operations that run outside `execute` write their traces to the session log under `--debug-log`, as commands do.
- Behaviour changes: scenarios with only TLE and ground objects export exactly as before; scenarios with an Earth element satellite and a bound, verified `geocentricTtScaled` GM now export instead of being refused.

### Validation

- 3 new ui-egui tests: with a verified snapshot, the element satellite in the export world sits at the snapshot's ICRF mission state with a track, at the same position as in the interactive view, and Map, Orbit2d and Globe exports succeed; with no snapshot and with a stale one (the GM binding changed directly) all three views refuse without overwriting an existing file; with a verified snapshot but a second, Mars element satellite that has no GM, the export is refused. Trace classes are checked record by record, and the traces contain no object names or paths. The existing export refusal tests needed no change.
- Mutation check (7 mutations, each making tests fail; they pass after restoring, with nothing left in the source): the export resolver back to `interactive_mission_state`; element satellites refused unconditionally; the element gate dropped; the empty-GM orbit periods kept; snapshot staleness ignored; a wrong GM source class traced; the per-satellite pre-resolution dropped.
- ui-egui (104 tests, 1 ignored) and engine tests pass; `cargo clippy --workspace --all-targets -D warnings` is clean.
- Complete local `cargo xtask ci` passes (Windows): WASM, knowledge pack, 54 bilingual documents and the layer check of 22 packages; external-kernel/specific GPU ignored tests were not enabled.

### Limitations

- Left for later P1b iterations: the silent analytic fallback for scene bodies in render; `universe_scene_options` still uses an empty GM map for its other callers (the export now overrides its orbit periods and GM sources from the snapshot).
- The export depends on the background GM verification; the web build has no background verification, so scenarios with element satellites still cannot be exported there. `BarycentricTdbScaled` element satellites have no track even when verified.
- Element satellites are still refused in the `ecef`/`itrf` frames; SPK satellite export remains refused.
- P1a leftovers: the owner defaults to Earth when no body is given; `body.set` accepts 3 of the 32 bodies the UI offers; `render::CentralBody` keeps its own string tables.

## [0.1.76] - 2026-12-14

### Changes

- Plan stage P1b (same object/TAI/frame/origin gives the same input across entry points; every state traces to its source): when the orbit report of an element satellite added its `parent_state_source` column, the command rebuilt the sample times itself with `from + (to - from) * index / 10.0`, duplicating `samples = 10` inside `orbit_report`, and called `element_host_state` directly, outside the mission state snapshot, without a trace and without checking the row count. Changing the grid in one place would have silently shifted the provenance column against the state rows.
- The report crate now owns the single sample grid, `ORBIT_REPORT_SAMPLES` / `orbit_sample_minutes` (it checks for a finite, increasing range and returns 11 times), and both the state rows and the provenance column use it. The source comes from the new `MissionSnapshot::orbit_host_source`, the same host query the mission state is composed from, offered only for element satellites. A row count that differs from the grid is an error.
- Report output is unchanged: in today's reachable case (Earth `geocentricTtScaled` elements) every row still reads `identity (Earth geocentric origin)`.
- New DEBUG traces `report::orbit_sample_minutes` (start and end minutes, sample count, time scale; the times or an error) and `engine::orbit_host_source` (minutes, time scale, owner NAIF id; the source class identity/analytic/kernel or an error class). The full source label can name kernel files, so only its class is recorded; object names are never recorded.

### Validation

- 2 new report tests: the grid has 11 evenly spaced times including both ends and is traced, and empty, NaN and overflowing ranges are rejected; the `minutes` column of `orbit_report` equals the formatted grid.
- 2 new engine tests: for an Earth element satellite with a verified GM, every orbit-report row has the provenance column, the minutes traced by `engine::orbit_host_source` equal the report's `minutes` column row by row, each row's position equals `object.state` (ICRF, 1e-3 km) at that time, and the traces contain no object names or paths; a TLE satellite, an unknown object and a NaN time are refused with error classes.
- Mutation check (5 mutations, each making the new tests fail; they pass after restoring, with nothing left in the source): the command builds its own grid with a different denominator; `orbit_report` uses a private grid; the length check is removed together with a shorter grid; every row asks for the source at the start time; the wrong source class is traced.
- report (10 tests), engine (160 tests, 5 ignored), automation, CLI and ui-egui tests pass, and the existing report tests needed no change; `cargo clippy --workspace --all-targets -D warnings` is clean.
- Complete local `cargo xtask ci` passes (Windows): WASM, knowledge pack, 54 bilingual documents and the layer check of 22 packages; external-kernel/specific GPU ignored tests were not enabled.

### Limitations

- Routes that still bypass the mission state service, left for later P1b iterations: the GUI report PNG export using `interactive_mission_state` with an empty GM map; the silent analytic fallback for scene bodies in render; `universe_scene_options` with an empty GM map.
- Element satellites are still refused in the `ecef`/`itrf` frames; the provenance column is offered only for element satellites.
- P1a leftovers: the owner defaults to Earth when no body is given; `body.set` accepts 3 of the 32 bodies the UI offers; `render::CentralBody` keeps its own string tables.

## [0.1.75] - 2026-12-14

### Changes

- Plan stage P1b (same object/TAI/frame/origin gives the same input across entry points): `object.subpoint` called `Scenario::object_subpoint` directly, so a satellite's Earth-fixed position came from raw scenario data, outside the mission state service, without the verified GM and without a trace; facilities and targets returned latitude, longitude and height for any body without saying which body. Satellites now take the 0.1.74 body-fixed mission state (the same GM snapshot and refusals), converted to WGS84 geodetic coordinates, and are offered only when Earth-owned; facilities and targets still return their stored latitude, longitude and height.
- Results gain `body` (the owner) and `datum` (WGS84 for Earth, the reference ellipsoid elsewhere). Existing fields are unchanged.
- Behaviour changes: Earth TLE subpoints are unchanged within 1e-9 degrees / 1e-9 km; facility and target values are unchanged; Earth element satellites with a verified `geocentricTtScaled` GM bound now get a subpoint instead of an error; non-Earth-owned satellites now get an explicit "only for Earth-owned satellites" error; sensors and SPK satellites stay refused.
- New DEBUG trace `engine::cmd_object_subpoint` (object kind, minutes, time scale; owner, datum and latitude/longitude/height, or an error class), without object names.
- Access keeps reading facility and target latitude and longitude from their stored values: those values define the site rather than derive from a state, so this is kept and recorded here.

### Validation

- 4 new engine tests: with a non-default EOP, an Earth TLE satellite's subpoint at two epochs equals the geodetic coordinates of its body-fixed `object.state` position and the old scenario route (1e-9); an Earth element satellite with a verified GM has a subpoint equal to the geodetic coordinates of its body-fixed state, with a height in the expected range for a 7000 km orbit, where the old route failed; an Earth facility and a Mars target return their exact stored values with body and datum; a Mars element satellite, an SPK satellite, a sensor and an unknown object are refused, and the trace has success and failure records with no object names.
- Mutation check (5 mutations, each making the new tests fail; they pass after restoring, with nothing left in the source): satellites back on the scenario route; the ICRF state instead of body-fixed; the Earth-owner check dropped; a wrong datum label; the snapshot GM dropped.
- engine (158 tests, 5 ignored), scenario, access, automation, CLI and ui-egui tests pass, and the existing `object.subpoint` tests needed no change; `cargo clippy --workspace --all-targets -D warnings` is clean.
- Complete local `cargo xtask ci` passes (Windows): WASM, knowledge pack, 54 bilingual documents and the layer check of 22 packages; external-kernel/specific GPU ignored tests were not enabled.

### Limitations

- Routes that still bypass the mission state service, left for later P1b iterations: per-row host re-evaluation in the orbit report; the GUI report PNG export using `interactive_mission_state` with an empty GM map; the silent analytic fallback for scene bodies in render; `universe_scene_options` with an empty GM map.
- Element satellites are still refused in the `ecef`/`itrf` frames; non-Earth-owned satellites have no subpoint; sensors are not offered a subpoint.
- P1a leftovers: the owner defaults to Earth when no body is given; `body.set` accepts 3 of the 32 bodies the UI offers; `render::CentralBody` keeps its own string tables.

## [0.1.74] - 2026-12-13

### Changes

- Plan stage P1b (same object/TAI/frame/origin gives the same input across entry points): the body-fixed branch of `object.state` called `Scenario::object_state_body_fixed` directly and bypassed the mission state service: it added and then subtracted an analytic host position, ignored kernel hosts, verified GM bindings and the 0.1.70 no-fallback rules, and had no trace. It now goes through the new `MissionSnapshot::mission_state_body_fixed` / `Engine::mission_state_body_fixed`, sharing one snapshot with the ICRF branch.
- Surface objects (facilities, targets and sensors on facilities) are converted once from their stored latitude, longitude and height by the new `Scenario::surface_body_fixed`: the WGS84 geodetic formula for Earth, the reference ellipsoid elsewhere, with zero velocity. The result does not depend on how the host's inertial state is sourced, so with a kernel-described Mars host the ICRF result stays refused while the body-fixed result is available and unchanged. Bodies with no rotation model (such as Titan) stay refused.
- Satellites and sensors on them: the ICRF mission state (the same GM snapshot and refusals), minus the host state it was built from (`element_host_state` for element satellites, `resolved_host_state` otherwise), rotated once: to ITRF with the scenario EOP for Earth, with the IAU rotation model elsewhere; velocity remains a 1 s TAI central difference. SPK satellites stay refused.
- Behaviour changes: Earth TLE results are unchanged within 1e-9 km; surface positions are unchanged within about 1e-9 km and their velocity becomes exactly zero instead of round-trip rounding noise; Earth element satellites with a verified `geocentricTtScaled` GM bound, previously always refused in body-fixed, are now available and report `gmSource`. Surface results gain `positionModel`; satellite results gain `parentSource`/`parentAccuracy` or `gmSource`/`orbitModel`, as in the ICRF branch.
- New DEBUG traces `engine::mission_state_body_fixed` (object kind, minutes, time scale; owner NAIF id, body-fixed position and velocity, or an error class) and `Scenario::surface_body_fixed` (owner and position, or an error class); neither records object names, and errors are recorded by class only. The `object.state` provenance fields moved into a shared helper.

### Validation

- 6 new engine tests: with a non-default EOP, an Earth TLE satellite's body-fixed state equals its ICRF `object.state` rotated independently to ITRF, the `itrf` result and the old scenario route (1e-9 km); an Earth facility equals the WGS84 formula written out in the test, a Mars facility the reference-ellipsoid formula written out in the test, a sensor its facility, all with zero velocity; with a Mars SPK loaded the ICRF result is refused and the body-fixed result is unchanged; a Titan facility is refused; an Earth element satellite with a verified GM has a body-fixed state equal to its ICRF state rotated to ITRF, where the old route failed; a Mars element satellite is refused for the same reason in ICRF and body-fixed, an SPK satellite is refused, and the trace has success and failure records with no object names.
- Mutation check (8 mutations, each making the new tests fail; they pass after restoring, with nothing left in the source): the command calling the scenario route again; Earth rotation ignoring the scenario EOP; no rotation; a wrong velocity scale; a sphere instead of the reference ellipsoid; a non-zero surface velocity; no rotation-model gate; the snapshot GM dropped.
- Only Earth-owned satellites can produce a state today, so skipping the host subtraction or using the analytic host are not observable in tests and were not counted.
- engine (154 tests, 5 ignored), scenario (61), automation, CLI and ui-egui (101, 1 ignored) tests pass; `cargo clippy --workspace --all-targets -D warnings` is clean.
- Complete local `cargo xtask ci` passes (Windows): WASM, knowledge pack, 54 bilingual documents and the layer check of 22 packages; external-kernel/specific GPU ignored tests were not enabled.

### Limitations

- Other routes that still bypass the mission state service are left for later P1b iterations: `object.subpoint`; facility/target latitude and longitude in access; per-row host re-evaluation in the orbit report; the GUI report PNG export using `interactive_mission_state` with an empty GM map; the silent analytic fallback for scene bodies in render; `universe_scene_options` with an empty GM map.
- Element satellites are still refused in the `ecef`/`itrf` frames, inconsistently with body-fixed; aligning them is a separate iteration. Body-fixed SPK states wait for coordinate-scale-aware provenance. IAU rotation accuracy is unmeasured (`unverified`).
- P1a leftovers: the owner defaults to Earth when no body is given; `body.set` accepts 3 of the 32 bodies the UI offers; `render::CentralBody` keeps its own string tables.

## [0.1.73] - 2026-12-13

### Changes

- Corrected the frame rotation direction (numerical behaviour change): the IERS/ERFA matrices R1, R2 and R3 are passive (frame) rotations, while `Mat3::rot_*` are active (vector) rotations. `frames` had transcribed the frame-bias, precession, nutation and polar-motion formulas literally with the active helpers, so all four were applied in the inverse direction. New `frame_rot_x/y/z` helpers negate the angle, and all four matrices are now written through them; the Earth rotation angle was already correct and is unchanged.
- Impact and migration: every conversion between ICRF and J2000, MOD, TOD and ECEF/ITRF changes, by about 0.67 degrees near 2026, which is tens to a hundred kilometres at LEO altitude. Earth-fixed states and ground tracks of element satellites, inertial states of facilities, and access and report results that depend on these conversions change accordingly. TLE satellites on the TEME to ITRF path are essentially unchanged in Earth-fixed coordinates because precession and nutation cancel there, but their ICRF states change. SPK states change by about 2e-7 relative through the J2000 to ICRF bias. The project file format and saved data are unchanged.
- Plan stage P1b (independent numerical tests for natural-satellite owner chains): new `crates/engine/src/unit_tests/owner_chain_tests.rs` builds Moon (through the Earth-Moon barycentre) and Titan (through the Saturn barycentre and the SSB) owner chains from synthetic SPK edges. `resolved_host_state`, `mission_host_position`, scene body positions, and `object.state` for SPK spacecraft owned by the Moon and Titan (geocentric global, relative to the owner, and SSB origin) are compared with expected values summed by hand in the test and rotated with a first-order frame-bias matrix written from the published IERS 2010 angles. A chain with a missing edge is an error with no analytic fallback and becomes correct once the edge is loaded. Moon-owned Keplerian elements stay refused even with a verified GM bound, and a Moon facility on a kernel host stays refused.
- These independent tests are what exposed the rotation-direction error: every earlier non-Earth host test compared against the engine's own `kernel.state`, and the `frames` tests checked only round trips and orthogonality.

### Validation

- 5 new `frames` tests against published values or closed forms: the bias matches the published IERS rb matrix within 1e-14 per element; bias with precession matches the ERFA pmat06 test matrix (TT = MJD 50123.9999) within 5e-8; over 26 years the J2000 equinox advances in right ascension and declination at the published annual rates (about 46.12"/yr and 20.04"/yr) within 2"; nutation places the mean equinox at (cos dpsi, sin dpsi cos eps, sin dpsi sin eps) in TOD within 1e-14; polar motion places the CIP at (xp, -yp, 1) in the ITRS within 1e-12. Before the fix, a one-off probe showed reversed signs for ICRF to J2000 and ICRF to MOD (2026).
- 6 new engine owner-chain tests: positions agree to 1e-12 relative, and a missing frame bias would show as about 1e-7 relative; velocities agree to 1e-7 relative (including the TDB to TAI rescaling).
- Mutation check (9 mutations, each making the new tests fail; they pass after restoring, with nothing left in the source): the bias, precession, nutation and polar-motion matrices each back in the old active form; SPK evaluation skipping the J2000 to ICRF rotation; reversed SPK edges not negated; host states relative to the SSB; a broken chain falling back to the analytic ephemeris; relative states taken from the owner's parent.
- Whole-workspace tests: 805 passed, 22 ignored (external kernels or specific GPUs), including frames 26 and engine 148; `cargo clippy --workspace --all-targets -D warnings` is clean.
- Complete local `cargo xtask ci` passes (Windows): WASM, knowledge pack, 54 bilingual documents and the layer check of 22 packages; external-kernel/specific GPU ignored tests were not enabled.

### Limitations

- `precession_iau2006` in `stkcraft-mathlib` has the same direction error and swaps the zeta_A and z_A constant terms (+/-2.650545"); its `teme_to_icrf` also applies a GMST rotation that does not belong in TEME to ICRF. These functions are referenced only by the formula registry and their own tests, not by product code; they are left for a separate iteration.
- Nutation uses a short truncated series of leading terms and polar motion neglects s'; their accuracy is unmeasured (`unverified`). The bias and precession are checked only against published test matrices, which is not a mission-accuracy claim.
- The owner-chain tests use synthetic kernels. Keplerian elements owned by a moon wait for coordinate-scale-aware states; surface objects on a kernel-described host stay refused; Titan and Phobos have no IAU rotation model.

## [0.1.72] - 2026-12-13

### Changes

- Plan stage P1b (cache keys include the kernel version and EOP): `SceneRevision` gains two content identities. The kernel-set identity is a domain-tagged SHA-256 over each kernel's kind, origin (user-supplied or managed catalog) and content SHA-256 in priority order, each length-prefixed, without paths. The EOP identity is a SHA-256 over the canonical bit patterns of UT1−UTC, xp and yp (-0.0 as 0.0, every NaN as one value) plus source and version, and is empty when the scenario has no EOP. The public accessors `kernel_set_sha256()` and `eop_sha256()` return lowercase hex.
- Both identities are computed on every call and never cached, so direct changes to the scenario or kernel set cannot leave them stale. Before, the revision held only the number of loaded kernels, so kernel sets of the same size with different content were indistinguishable, and undoing back to the same EOP could not be recognised as the same data. The UI trajectory cache and the automation screenshot compare the whole struct, so they only become stricter and their code is unchanged.
- Every loaded kernel gains a content SHA-256: SPK uses its verified hash, and every other kernel, including binary PCK/CK that had no content identity at all before, hashes the bytes already read into memory. `text_sha256` keeps its meaning, and binary kernels still reject an expected SHA.
- New DEBUG record `scene.revision` (`Engine::scene_revision`): the outcome or no_scenario, the revision counter, the kernel count, the kernel-set digest, whether an EOP is present and its digest. It is written once per change, since the UI calls it every frame, and records no paths, object names, EOP values or source text. The two pure helpers are covered at this boundary.
- The stale manual SPK load check stays count-based, now with the reason noted: kernels are only ever added.

### Validation

- New engine tests: the kernel-set identity differs when content, origin or priority order differs at the same count, and equal content in another engine gives an equal identity; a synthetic binary PCK gets a byte-level content hash, an expected SHA is still rejected, and two different PCKs differ; EOP -0.0/0.0 and all NaNs agree, changing source, version or a value changes the identity, and length prefixes keep "ab"+"c" apart from "a"+"bc"; after `eop.set`, `edit.undo` restores the original EOP identity exactly while the revision as a whole differs, setting the same values again gives the same identity, and a direct scenario change shows at once. Diagnostics tests: repeated calls give one record and a change gives another, no scenario gives a no_scenario record, path and EOP-source sentinel text never appear, and nothing is recorded with DEBUG off.
- Mutation check: sorting the kernel list, dropping source/version, hashing the count instead of the content, leaving the binary content hash empty, dropping the length prefixes, dropping the -0.0 normalisation and disabling the dedupe (7 in all) each make the new tests fail; they pass after restoring, with nothing left in the source.
- engine (142 tests, 5 ignored), automation, ui-egui (101 tests, 1 ignored) and CLI tests pass; `cargo clippy --workspace --all-targets -D warnings` is clean.
- Complete local `cargo xtask ci` passes (Windows): WASM, knowledge pack, 54 bilingual documents and the layer check of 22 packages; external-kernel/specific GPU ignored tests were not enabled.

### Limitations

- `.stkcraft` files do not store the EOP source and version (`EopFile` keeps only the three values), so the EOP identity may differ after reopening. EOP is still a single value, not an IERS table. The leap table is compiled in and is not part of the identity. The stale manual-load check is still count-based. Independent numerical tests of natural-satellite owner chains are left for a later iteration.

## [0.1.71] - 2026-12-13

### Changes

- Plan stage P1b (reject missing dependencies before solving): the access solver `compute_access_with_resolver` gains a `preflight` that runs before any interior sample or boundary refinement. Through the same `evaluate` path sampling uses, it resolves both endpoints once at the window start and once at the stop. When a state cannot be resolved at a bound (for example missing verified GM, an unavailable host source or SPK coverage that ends early), it returns the new `AccessError::Dependency` at once, naming the start or stop bound and its minutes with the original cause. Before, such problems surfaced only when sampling reached them, so a gap at the stop bound was found after the whole interval had been sampled. `access.compute` and `report.generate` (`kind: access`) use the same solver.
- Only a failed state resolution (`AccessError::Scenario`) becomes `Dependency`; configuration errors such as a non-Earth host, a missing tracking target or a parent without a position keep their own variant. The message includes the original cause text, so existing tests that check the cause need no change.
- New DEBUG traces: `access::preflight` (bound, minutes from the scenario epoch, time scale, ECEF, constraint count, and the result or error class) and `access::compute_access_with_resolver` (start and stop minutes, step, tolerance, constraint count, and the window count or error class); neither records object names, and errors are recorded by class only. access gains the `stkcraft-trace` (L0) dependency.

### Validation

- New access test: with a resolver that fails for the ISS after minute 9, a [-10, 10] minute request at a 1 s step (about 1200 samples) fails with `Dependency` at the stop bound (10 minutes), the message keeps the original cause, and the resolver is called at most 4 times; a working resolver still finds 1 window; both traces have success and failure records with no object names. The existing `TrackingTargetMissing` test confirmed that only resolution failures should be wrapped.
- Mutation check: removing the preflight call, not wrapping resolution failures, and using the start time for the stop bound each make the new test fail; it passes after restoring, with nothing left in the source.
- access (16 tests), engine (135 tests), report, automation, CLI and ui-egui tests pass; `cargo clippy --workspace --all-targets -D warnings` is clean.
- Complete local `cargo xtask ci` passes (Windows): WASM, knowledge pack, 54 bilingual documents and the layer check of 22 packages; external-kernel/specific GPU ignored tests were not enabled.

### Limitations

- The preflight checks only the start and stop bounds; coverage gaps inside the interval still fail during sampling. The orbit report has only 11 samples and gets no preflight. EOP and kernel content identity in `SceneRevision`, and independent numerical tests of natural-satellite owner chains, are left for later iterations.

## [0.1.70] - 2026-12-13

### Changes

- Plan stage P1b (explicit source, no silent fallback): when no SPK chain from a host body to Earth exists, the engine's `kernel_host_state` no longer always falls back to the analytic ephemeris. The analytic ephemeris (still labelled `analytic`, accuracy unverified) is kept only when no loaded SPK describes the body. When a loaded SPK does describe it (as a segment target, or as the centre of a natural-body segment) and the requested epoch is outside coverage or has no chain to Earth, the result is an error naming the body, NAIF id, ET and the earliest and latest ET of the loaded segments. **Behaviour change:** such epochs used to get an analytic position silently; `mission_state`, `object.state`, `mission_host_position` and their callers now return an error.
- New DEBUG trace `engine::kernel_host_state`: input NAIF id, TAI epoch and time scale; output `kernel` (with the geocentric ICRF position and velocity), `absent`, or the error.

### Validation

- New engine test: with only a Jupiter kernel loaded, Mars stays analytic; after loading a Mars kernel covering only ET [et+1000 s, et+2000 s], the Mars host state errors at the scenario epoch (naming NAIF 499), resolves from the kernel 1500 s later and matches `kernel.state` at the same ET within 1e-9 km; the Mars facility's `mission_state` and `object.state` fail while the Earth satellite is unaffected; trace records cover the error and kernel outcomes. All existing engine tests pass unchanged.
- Mutation check: treating every coverage as absent, matching only segment centres (dropping the target match), and dropping `outcome` from the trace each make the new test fail; it passes after restoring (the script's automatic restore of the third mutation stopped on a non-unique match; it was restored with an edit anchored to that one line, checked for residue, and the tests were run again).
- engine (135 tests), render, ui-egui, automation and CLI tests pass; `cargo clippy --workspace --all-targets -D warnings` is clean.
- Complete local `cargo xtask ci` passes (Windows): WASM, knowledge pack, 54 bilingual documents and the layer check of 22 packages; external-kernel/specific GPU ignored tests were not enabled.

### Limitations

- The error reports only the earliest start and latest stop ET of the loaded segments, not gaps between them. Dependency preflight before access and report solving, EOP and kernel content identity in `SceneRevision`, and independent numerical tests of natural-satellite owner chains are left for later iterations. Natural-body trajectory batches and scene body states already mark missing states as unavailable and are unchanged.

## [0.1.69] - 2026-12-13

### Changes

- Plan stage P1a (camera focus never changes mission data, project plan line 67): a test only; no production code changes and no behaviour change. Reading the code confirmed that the UI's `StkApp::central_body` is view state: it is read from the engine (`sync_engine_display`) and never written back. Selecting a body changes the display central body and the camera focus together, which couples two view settings, not mission data. Existing tests only checked the engine's display central body and frame, not owners, units or saved orbits.
- New ui-egui test `camera_focus_and_body_selection_never_change_owners_units_or_saved_orbits`: with a Mars facility and the length unit set to `nmi`, it runs `select_body` for all 32 bodies, `set_focus` for mars, titan, sun, STATION and earth, `view.solar_inner`, `view.solar_system`, `view.galaxy`, `view.focus.moon`, `view.focus.jupiter` and a camera reset, then asserts that the saved project bytes, scene revision, undo history, engine clock and the ICRF `object.state` of ISS, MARS-BASE and STATION are unchanged.

### Validation

- Mutation check: adding `frame.set` to `select_body`, advancing the engine clock in `focus_universe`, and adding `body.set` to the palette's `view.focus.*` each make the new test fail (the first and third report a changed saved project, the second a moved engine clock); it passes after restoring, with nothing left in the source.
- ui-egui passes 101 tests with 1 ignored; `cargo clippy --workspace --all-targets -D warnings` is clean.
- Complete local `cargo xtask ci` passes (Windows): WASM, knowledge pack, 54 bilingual documents and the layer check of 22 packages; external-kernel/specific GPU ignored tests were not enabled.

### Limitations

- The test drives `StkApp` methods and command entry points, not real mouse input; DEBUG traces are unchanged because no production function was added or changed. Selecting a body in the UI still changes both the display central body and the camera focus (a view-layer design left as is); the `render::CentralBody` string tables, the engine accepting 3 display central bodies while the UI offers 32, and the Earth default owner when creating objects are left for later iterations.

## [0.1.68] - 2026-12-13

### Changes

- Plan stage P1a (unsupported capability rejected explicitly): new `scenario::parse_owner_body` and `OwnerBodyError` separate an unknown name from a catalogue body that is not one of the 32 typed bodies. The latter (such as Phoebe or Janus) used to report 'unknown body', like a misspelt name; it now says it is not supported as a dynamical owner.
- Project file loading (`parse_object_body`) returns the new `ScenarioError::UnsupportedOwner` (carrying only the catalogue id) for the latter, while an unknown name still returns `Corrupt("unknown body ...")`. The engine's `object_body_param` (`body` / `parentBody` parameters) returns `<key>: <catalogue id> is in the catalogue but is not supported as a dynamical owner` for the latter, and `unknown solar-system body` for an unknown name. Both share one parser and ignore ASCII case and surrounding whitespace.
- New DEBUG trace `scenario::parse_owner_body`: records only the character count of the input, never the text; the result is the owner NAIF id or an error class (with the catalogue id and NAIF id when unsupported).

### Validation

- New scenario test: `" Mars "` and `TITAN` parse; `" PHOEBE "` and `Janus` are unsupported; `xyz`, the empty string, `Saturn VI` and `milky-way` are unknown; trace records contain no raw input; loading a project whose facility owner is `phoebe` fails with `UnsupportedOwner`, and with `xyz` fails with `Corrupt`. New engine test: `" PHOEBE "` through both `body` and `parentBody` is reported as unsupported, `xyz` as unknown, `Titan` creates a facility, failed calls add no facility, and each outcome has a trace record.
- Mutation check: reporting a catalogue hit as unknown, mapping unsupported to `Corrupt` on load, and reporting unsupported as unknown in the engine each make the new tests fail; they pass after restoring.
- scenario, engine (134 tests), automation and CLI tests pass; `cargo clippy --workspace --all-targets -D warnings` is clean.
- Complete local `cargo xtask ci` passes (Windows): WASM, knowledge pack, 54 bilingual documents and the layer check of 22 packages; external-kernel/specific GPU ignored tests were not enabled.

### Limitations

- Creating an object with neither `body` nor `parentBody` still defaults the owner to Earth; it is not made mandatory. The `render::CentralBody` string tables, the UI changing both the display central body and the camera focus when a body is selected, and the engine accepting 3 display central bodies while the UI offers 32 are left for later iterations.

## [0.1.67] - 2026-12-13

### Changes

- Plan stage P1a (unified identity): the two display central body types convert through `BodyId` instead of hand-written string matches. `scenario::CentralBody` gains `ALL`, `body_id()` and the parser `CentralBody::parse` (ignoring ASCII case and surrounding whitespace); the 32-variant `render::CentralBody` gains the total mappings `typed_body()`, `from_body_id()` and `from_scenario()`.
- The engine's `body_param` and the UI's `parse_central_body` call `CentralBody::parse`, removing two separately maintained earth/sun/moon string tables. **Minor behaviour change:** `body.set` now accepts names with surrounding whitespace (such as `" MOON "`); other names still fail with `body: expected earth, sun or moon`.
- New DEBUG traces: `scenario::CentralBody::parse` (records only the character count of the input, never the text; outputs the central body and NAIF id) and `engine::body_param` (whether the parameter is present, and the result or error). `body_id`, `typed_body`, `from_body_id` and `from_scenario` are const mappings that cannot log at run time; their callers' traces cover them.

### Validation

- New tests: the 3 display bodies round-trip by name and upper-case name, `" Moon "` parses, `mars`, the empty string, `earth2` and `phoebe` return `None`, the bodies map to NAIF 399/10/301, and trace records contain no raw input; all 32 `BodyId` values map one to one onto `render::CentralBody`, consistent with `body_slug` and `from_id`, and the 3 display bodies give the same body through `from_scenario`; engine `body.set` accepts `" MOON "`, rejects `mars` and a missing parameter without changing the scenario, with a trace record for each; the UI `parse_central_body` returns the right body through the typed path.
- Mutation check: mapping Io to Europa in `typed_body` makes the render test fail; returning Earth from `from_scenario` makes the UI test fail; a case-sensitive direct comparison in `parse` makes the scenario test fail; dropping the NAIF id from the `body_param` trace makes the engine test fail. All pass after restoring (the script's automatic restore of the second mutation stopped on a non-unique match; it was restored by hand and the tests and clippy were run again).
- scenario, render, engine (133 tests), ui-egui (100 tests), automation and CLI tests pass; `cargo clippy --workspace --all-targets -D warnings` is clean.
- Complete local `cargo xtask ci` passes (Windows): WASM, knowledge pack, 54 bilingual documents and the layer check of 22 packages; external-kernel/specific GPU ignored tests were not enabled.

### Limitations

- `render::CentralBody::from_id`, `engine_code` and `as_str` remain separate string tables, kept consistent with `BodyId` only by tests; selecting a body in the UI still changes both the display central body and the camera focus; the engine accepts only Earth, Sun and Moon as display central bodies while the UI offers 32; and an untyped catalogue body such as Phoebe used as an owner still reports 'unknown body'. These are left for later iterations.

## [0.1.66] - 2026-12-13

### Changes

- Plan stage P1a (owner, focus and origin kept apart): `ObjectState` loses its `body: CentralBody` field, so a mission state carries only the dynamical owner `parent_body`. The scenario's display central body is a view setting and no longer rides inside mission states.
- The `body` field of `object.state` is now the object's owner on every path (ICRF and other frames, body-fixed and SPK), equal to `parentBody`; a new `centralBody` field reports the scenario's display central body. **Behaviour change:** before, the ICRF and SPK paths returned the display central body in `body` (for example `moon` after `body.set moon`) while the body-fixed path returned the owner, so one field had two meanings. Control-channel, CLI and MCP callers that relied on the old meaning should read `centralBody`.
- New DEBUG trace `engine::cmd_object_state`: the requested frame, origin and minutes, and the returned frame, origin, `body`, `parentBody`, `centralBody` and unit, or the error; object names are not recorded.

### Validation

- New engine test: after `body.set moon`, a Mars facility and an Earth satellite report their own owner in `body` and `parentBody` on both the ICRF and body-fixed paths, with `centralBody` = `moon`; the ICRF position of the same object is unchanged by the display central body; trace records cover success and failure (body-fixed with a heliocentric origin) and contain no object name. The control-channel and CLI tests now assert `body` is the owner and `centralBody` is `moon`; two scenario tests now assert `parent_body`.
- Mutation check: putting the display body back into `body` on the main path, putting the owner into `centralBody` on the body-fixed path, and dropping `centralBody` from the trace each make the new test fail; it passes after restoring.
- scenario, access, render, engine (132 tests), automation and CLI tests pass; `cargo clippy --workspace --all-targets -D warnings` is clean.
- Complete local `cargo xtask ci` passes (Windows): WASM, knowledge pack, 54 bilingual documents and the layer check of 22 packages; external-kernel/specific GPU ignored tests were not enabled.

### Limitations

- The SPK path's `body`/`centralBody` change has no dedicated new test; it relies on the same field construction as the other paths. `scenario::CentralBody` and `render::CentralBody` still convert through strings; selecting a body in the UI still changes both the display central body and the camera focus; and an untyped catalogue body such as Phoebe used as an owner still reports 'unknown body'. These are left for later iterations.

## [0.1.65] - 2026-12-13

### Changes

- Plan stage P1a (identity and owner): the catalogue row `BodySpec` and the 32 typed bodies `BodyId` are linked by NAIF integer id instead of display name. `BodySpec::body_id` and `BodyId::catalog_body` look up by NAIF id, and `BodyId::from_naif_id` and `BodyCatalog::by_naif_id` are new. Before, renaming a display name silently broke the link, and a row with the same name but a different NAIF id was taken for a typed body.
- One parent source: the engine's `resolved_host_state` checks owner chains with `BodyId::parent` directly instead of lowercasing the body name, reading the catalogue parent string and parsing it back.
- `BodyId::chain` bounds its walk by the hierarchy size. The parent table is a fixed match and tests prove it acyclic; the bound stops a future bad edit from looping.
- New DEBUG traces: `ephem::BodyId::from_naif_id`, `BodyId::chain`, `BodyId::catalog_body`, `BodySpec::body_id`, `BodyCatalog::by_naif_id`, and `engine::resolved_host_state` (NAIF id, TAI epoch, recursion depth, source, geocentric ICRF position and velocity, or the error).

### Validation

- New tests: the 164 catalogue NAIF ids and names are unique; all 32 typed bodies round-trip by NAIF id, `BodyId::parent` matches the catalogue `parent` for each, and every owner chain starts at the Sun, ends at the body and has at most 3 entries; unknown ids (0, -1, 3, 4, 609, `i32::MAX`) return `None`; a renamed row still resolves to Titan by NAIF id, and a row named Titan with another NAIF id does not; found and missing trace records for the five lookups; with the Sun supplied by a kernel, the engine rejects the analytic Mars state through a depth-1 Sun trace record and records the depth-0 error.
- Mutation check: reverting `body_id` to a display-name lookup makes the rename test fail; making the Sun Charon's parent makes the parent-agreement test fail; removing the typed parent check in the engine makes the engine test fail. All pass after restoring.
- ephem passes 64 tests and engine 131 (previously 61 and 130); `cargo clippy --workspace --all-targets -D warnings` is clean.
- Complete local `cargo xtask ci` passes (Windows): WASM, knowledge pack, 54 bilingual documents and the layer check of 22 packages; external-kernel/specific GPU ignored tests were not enabled.

### Limitations

- Only the 'unique ids, one parent table' part of P1a is done. `ObjectState.body` still carries the scenario display central body, so the `body` field of `object.state` means different things on different paths; `scenario::CentralBody` and `render::CentralBody` still convert through strings; and an untyped catalogue body such as Phoebe used as an owner still reports 'unknown body' rather than 'not supported as an owner'. These are left for later iterations.

## [0.1.64] - 2026-12-13

### Changes

- Remove `time::TaiSeconds(f64)` and every legacy floating-point time function: `tai_from_utc`/`utc_from_tai`, the TT/GPS/TDB conversions (`tt_from_tai`, `tdb_from_tai`, `tai_from_tdb` and others), `tdb_rate_from_tai`, `tdb_elapsed_seconds`, `format_time`/`format_utc`/`format_iso8601`/`format_utcg`/`format_julian_date`/`format_mjd`, `minutes_to_seconds`, `gps_epoch_tai` and `GPS_EPOCH_TAI_SECONDS`; ephem removes `J2000_TDB_OFFSET_SECONDS`, which only tests used, and engine removes `engine_tai`. Instants exist only as integer-nanosecond `Epoch` values and formatting uses only `format_epoch` (ISO 8601/UTCG with 9 decimal places).
- `time` adds `epoch_from_tdb_seconds_since_j2000`, which inverts the same single-sine model from TDB seconds (SPICE ET) to an `Epoch` and returns an error for non-finite or out-of-range input.
- STK `.sc` import keeps exact `Epoch` values in `ImportedTime` (field `tai_seconds: Option<f64>` becomes `epoch: Option<Epoch>`), and `parse_epoch` converts UTC straight to `Epoch`; engine `scenario.import.sc` uses these epochs directly without a floating-point round trip. The response still contains `taiSeconds`, derived from the exact epoch.
- New DEBUG traces: `time::epoch_from_tdb_seconds_since_j2000`, `formats::stk_sc::parse_epoch` (records only the character count of the raw text, never the text) and `engine::imported_scenario_times`. formats gains the `stkcraft-trace` (L0) dependency.

### Validation

- time tests are rewritten with `Epoch`: the 2016-12-31 leap second, rejection of 1971, the 2027-05-19/20/21 freeze boundary, the GPS epoch (the GPS reading is exactly -7300 days), TT/GPS readings, formatting, TDB model vectors (rate and a 180-day TDB interval, including the NAIF example), a TDB forward/inverse round trip within 1 µs, the TDB reading at J2000.0 TT, and success and failure trace records for the inverse. formats adds tests that import times keep 37 ns, accept a leap second and reject invalid UTC; engine adds a test that imported start and stop are exact to the nanosecond and that reversed times fail without changing the scenario.
- Mutation check: changing the minus to a plus in the inverse iteration makes the TDB round-trip and ET=0 tests fail; they pass after restoring.
- `cargo test` for time, formats, ephem and engine passes and `cargo clippy --workspace --all-targets -D warnings` is clean.
- Complete local `cargo xtask ci` passes (Windows): WASM, knowledge pack, 54 bilingual documents and the layer check of 22 packages; external-kernel/specific GPU ignored tests were not enabled. ADR 0002 (zh and en) was then reworded from "internal TaiSeconds" to `Epoch`, and the knowledge pack generation, docs and changelog checks were rerun.

### Limitations

- TDB is still an independently unverified single-sine approximation. mathlib `formulas/time.rs` holds independent f64 reference implementations for the formula registry and is unchanged. The removed public functions have no compatibility fallback; external callers must use the `Epoch` API, and the `ImportedTime` field rename changes the formats public API. The `taiSeconds` JSON field is still a derived floating-point value limited by f64 precision.

## [0.1.63] - 2026-12-13

### Changes

- `time` adds `Epoch`-based `tt_seconds_since_j2000`, `tdb_seconds_since_j2000` and `tdb_rate`, plus the constant `J2000_TT_TAI_NANOSECONDS`: the difference from J2000.0 TT is taken in integer nanoseconds before a single f64 conversion. TDB still uses the existing single-sine model.
- ephem analytic ephemerides (`body_position_icrf`, Sun/Moon/planets), `body_state`, `BodyFrame`/`FramePath`, `universe::position`, `analytic_planet_preview_interval`, `SpkSet::body_state`, `spk_body_state` and `spice::et_from_tai` take `Epoch`; the ±0.5 s central difference for analytic body velocity uses checked `TimeSpan` arithmetic and returns an error when out of range.
- HPOP RK4/RKF45 time stepping uses checked `Epoch` addition; callers in scenario, render (3D snapshot and planet orbit preview) and engine pass `Epoch` directly instead of rounding at the boundary.
- New DEBUG traces: `time::tt_seconds_since_j2000`, `tdb_seconds_since_j2000`, `tdb_rate`; `ephem::body_state`, `analytic_body_position_icrf`, `universe::position`, `analytic_planet_preview_interval`, `SpkSet::body_state`, `spice::et_from_tai`; and `astro::hpop_state`.

### Validation

- New tests: TT seconds are zero at J2000.0 TT and keep 1 ns; the `Epoch` TDB and rate agree with the legacy f64 functions at 5 epochs (ET within 1e-6 s, rate within 1e-15); the central-difference velocity is exactly the difference of two positions 1 s apart, and an out-of-range epoch returns an error; success and failure trace records for `body_state` and the TDB conversion. `cargo test --workspace` passes and `cargo clippy --workspace --all-targets -D warnings` is clean.
- Mutation check: shifting the J2000 TT constant by 1 s makes the TDB equivalence test fail; changing the central-difference half step to 0.4 s makes the velocity test fail; both pass after restoring.
- Complete local `cargo xtask ci` passes (Windows): WASM, knowledge pack, 54 bilingual documents and the layer check of 22 packages; external-kernel/specific GPU ignored tests were not enabled.

### Limitations

- TDB is still an independently unverified single-sine approximation and numerical accuracy was not re-measured. `TaiSeconds` and the legacy f64 time functions remain in `time` for formatting, mathlib, STK import and `engine_tai`, and are not yet removed. `hpop_accel`, `rk4_step`, `rkf45_step`, `ephem_position`, `origin_position` and the `BodyFrame` methods changed only their signatures and are not traced individually; the `hpop_state` and `body_state` records cover them.

## [0.1.62] - 2026-12-13

### Changes

- Split `crates/engine/src/lib.rs` by command domain (7,766 to 2,210 lines): `cmd_*` handlers and their dedicated helpers move to `commands/{scenario,object,access,settings,report,kernel,standards,ai}.rs`, matching the `commands/*` convention in AGENTS.md; types, `impl Engine` blocks and the command registry stay in `lib.rs`. The eight test modules move unchanged to `src/unit_tests/`.
- Split `crates/ui-egui/src/lib.rs` by panel (7,764 to 2,038 lines): `StkApp` methods move to `panels/{access,report,kernels,palette,assistant,files,editing,canvas,sidebar,menubar,dialogs}.rs`; construction, `show` and state and display synchronisation methods stay in `lib.rs`; the test module moves to `src/unit_tests/tests.rs`.
- Mechanical move only: function bodies are unchanged, moved private functions become `pub(crate)`, existing `pub` items are unchanged and the public API is unchanged.

### Validation

- The move scripts assert the expected item at every start line; comparing the multiset of non-whitespace characters, the only differences are the `mod name { }` wrappers of the test modules in engine and ui-egui and one trailing comma added by rustfmt.
- Engine tests: 129 passed, 5 ignored; ui-egui: 100 passed, 1 ignored, the same as before the split. `cargo clippy --workspace --all-targets -D warnings` is clean.
- Complete local `cargo xtask ci` passes (Windows): WASM, knowledge pack, 54 bilingual documents and the layer check of 22 packages; external-kernel/specific GPU ignored tests were not enabled.

### Limitations

- File organisation only, no behaviour change; the moved functions gain no DEBUG traces. `commands/object.rs` (about 600 lines) and `panels/canvas.rs` (about 800 lines) remain large, and the `impl Engine` blocks are not split by domain.

## [0.1.61] - 2026-12-13

### Changes

- Unify state entry points (P1b): a desktop screenshot without a scenario now loads `scenario.sample` through the engine first, removing the second resolution path that combined `Scenario::sample` with raw `object_state`; every object state comes from `MissionSnapshot`.
- `access::compute_access` and `report::generate` are now test-only; production code reaches access and report computation only through an explicit resolver (the engine mission state).
- The no-scenario preview views (3D and map) contain no mission objects; their object resolver now returns an explicit "no scenario" error instead of falling back to raw scenario state. Body positions still use the analytic ephemerides as before.

### Validation

- New engine test: for the same object and time, the `object.state` command matches `mission_state`, and `access.compute` windows match windows computed directly with the mission-state resolver. Engine, access, report, ui-egui and desktop app tests pass; `cargo clippy --workspace --all-targets -D warnings` is clean.
- Complete local `cargo xtask ci` passes (Windows): WASM, knowledge pack, 54 bilingual documents and the layer check of 22 packages; external-kernel/specific GPU ignored tests were not enabled.

### Limitations

- For the sample TLE satellite the mission state equals the raw scenario state, so the consistency test pins the entry paths but cannot on its own show that the old paths gave wrong values; the desktop screenshot and UI preview branches have no dedicated automated test. The changed application entry and UI closures add no function-level DEBUG traces and rely on existing visualization and command records.

## [0.1.60] - 2026-12-13

### Changes

- frames `transform`, `transform_with_site` and `gast` take an integer-nanosecond `Epoch`; TT Julian centuries and UT1 days are differenced from J2000.0 in integer nanoseconds before a single f64 conversion. Remove the ambiguous public `tai_ut1` and `gmst`, and the GMST-approximation helpers `icrf_to_ecef`/`ecef_to_icrf` (no callers outside frames).
- `Scenario::time_at`, the render `time_at` and `WorldSnapshot.time` use `Epoch`; the render path that added f64 seconds directly now uses checked `Epoch` arithmetic, as does `astro::subpoint`, which returns an error when out of range.
- New DEBUG traces: `frames::transform`, `transform_with_site`, `gast`, `centuries_tt`, `ut1_days_since_j2000`; the ephem Sun/Moon TOD to ICRF rotation, `body_fixed_rotation` and `j2000_to_icrf`; `astro::subpoint` and `render::time_at`. EOP traces contain numeric fields only, not source strings.

### Validation

- New tests: UT1 days on 2016-12-31 and 2017-01-01 (86 401 s apart on TAI, exactly one UT1 day apart), the UT1-UTC offset, zero TT centuries at J2000.0 TT noon, and success and failure records for the traced functions. `cargo test --workspace` passes.
- Mutation check: removing `TAI_EPOCH_OFFSET` from the UT1 computation makes 4 tests fail; after restoring it all 21 frames tests pass.
- Complete local `cargo xtask ci` passes (Windows): fmt/Clippy, WASM, knowledge pack, 54 bilingual documents and the layer check of 22 packages; external-kernel/specific GPU ignored tests were not enabled.

### Limitations

- ephem (analytic ephemerides, body attitude, SPICE) and HPOP integration still compute with `TaiSeconds(f64)` and convert to `Epoch`, rounded to nanoseconds, only at the frames call boundary; `TaiSeconds` is not yet removed and the time system is not unified end to end. Numerical accuracy was not re-measured against external references.

## [0.1.59] - 2026-12-13

### Changes

- Add the L0 crate `stkcraft-trace` (step 1 of the function trace plan): lower-layer crates record DEBUG function results with `function_result`, and upper layers install a per-thread `Sink`. It performs no I/O, never panics and ignores re-entrant calls; each function keeps at most 16 records per scope, and the remainder is counted and summarised once as `function.suppressed` so sampling loops cannot flood the log.
- The engine `Diagnostics` implements `Sink`, and `Engine::execute` installs the session log while each command runs.
- Trace `Scenario::time_at` (the floating-point boundary from minutes to a TAI epoch): input minutes, scenario epoch, output epoch or error category (`non_finite`/`out_of_range`); object names and paths are not recorded.

### Validation

- New tests: 5 in trace (no field construction without a sink or with DEBUG disabled, cap and summary, nested restore, re-entrancy, thread isolation); 2 in scenario (success and both failure classes); 2 in engine (recorded only inside commands, nothing with DEBUG disabled, no object names). Engine, scenario and trace tests pass.
- Complete local `cargo xtask ci` passes (Windows); the layer check covers 22 workspace packages, including WASM, knowledge pack and bilingual documents; external-kernel/specific GPU ignored tests were not enabled.

### Limitations

- Only one lower-layer function is traced; calls outside commands (such as interactive frame rendering) and other threads are not recorded. The per-function coverage inventory and automated coverage gate are still not implemented.

## [0.1.58] - 2026-12-13

### Changes

- Add numerical acceptance tests for the access interval solver (gap N4): a closed-form straight overhead pass (elevation atan2(h, |vt|), range sqrt(h²+(vt)²)) checks that refined start and stop times are within `tolerance_s`; on the sample SGP4 pass, each window is compared with 1 s brute-force sampling and must agree within 1 s plus the tolerance.
- Record the sampling contract as a test: only windows longer than `step_s` are guaranteed to be detected; shorter windows may be missed.

### Validation

- `cargo test -p stkcraft-access` passes all 15 tests. Mutation check: temporarily reducing the bisection steps to 3 makes all three new tests fail; they pass again after restoring it.
- Complete local `cargo xtask ci` passes (Windows): workspace tests, fmt/Clippy, WASM, knowledge pack (regenerated for the version), 54 bilingual documents, layers, assets and versions; external-kernel/specific GPU ignored tests were not enabled.

### Limitations

- Tests only; the solver, command interface and project schema are unchanged. The brute-force comparison uses the same constraint predicate, so it validates interval search and refinement but not the elevation, line-of-sight or other geometry predicates themselves; no STK oracle comparison has been made.

## [0.1.57] - 2026-11-10

### Changes

- Make the CLI LSK fixture regression independent of Git checkout line endings: materialize LF and CRLF variants explicitly, each with its own fixed SHA-256.
- Preserve unsigned-load and wrong-hash rejection checks for both variants. Production kernel verification and CI workflows are unchanged.

### Validation

- Reproduce the existing test failure by using an LF fixture before the change; confirm the corrected regression passes for both LF and CRLF payloads.
- Complete local `cargo xtask ci` passes (workspace tests, fmt/Clippy, real WASM, knowledge, 54 bilingual documents, layers, assets and versions). Remote Linux validation is tracked on PR #1; external-kernel/specific GPU ignored tests were not enabled locally.

### Limitations

- Test-fixture portability only; no scientific algorithms, runtime schema, production APIs or actual kernel data are changed.

## [0.1.56] - 2026-11-10

### Changes

- Record the explicitly authorized public GitHub credit for @spacelibres (SpaceLibre.cn) in people.toml, with PR #1 as consent provenance; no real name, email or other person's entry.
- Clarify that contributor statistics and About integration remain planned. The CCSDS/NAIF documentation merge retains application code, schema and workflows unchanged.

### Validation

- Parse the TOML preference record and verify its sole entry, public display name, sync flag and consent link. Complete `cargo xtask ci` passes for 0.1.56, including workspace tests, fmt/Clippy, actual WASM checks, knowledge, 54 bilingual documents, layers, assets and changelogs; external-kernel/specific GPU ignored tests were not enabled.

### Limitations

- Preference data only; no generated contributor statistics or implemented About display is claimed. English documentation remains a draft; scientific and browser acceptance remain separately scoped.

## [0.1.55] - 2026-11-10

### Changes

- Integrate documentation branch bd3da07 (0111d4d, 17aaf6d, efed3d1 and bd3da07) onto code snapshot 331dcba, retaining code history and source unchanged.
- Include shared backends, NAIF readiness/loading, native CCSDS scientific exchange, the complete corpus audit and A01–A12 design corrections; retain current old-schema rejection and time/diagnostic plans.
- Reconcile dated schema 8/9 observations with current schema 11 and integer Epoch/TimeSpan adoption. Regenerate knowledge instead of overwriting newer commands.

### Validation

- Complete `cargo xtask ci` passes, including workspace tests, Clippy/fmt, real WASM checks, knowledge, 54 bilingual documents, layers, assets and changelog checks. All conflicts are resolved; 710 local links and unchanged application sources/assets/workflows were checked. External-kernel and specific GPU ignored tests were not enabled.

### Limitations

- Prepared integration branch; target main does not exist locally and no remote is configured. No main update or publication is claimed. Parallel uncommitted work is untouched; runtime/scientific acceptance remains separately scoped.

## [0.1.54] - 2026-11-10

### Changes

- Require verifiable DEBUG input, output or error contracts for new and modified production functions in the rules, including units, provenance, redaction and const-function boundaries.
- Trace TAI input, LSK digest and ET output or error category for `Engine::spice_et` in test mode.

### Validation

- Regression tests cover exact inputs and outputs using a synthetic LSK fixture and errors when no LSK is loaded.

### Limitations

- Project-wide function tracing and the automated coverage gate remain incomplete; many runtime functions are not covered. See the tracing coverage plan.

## [0.1.53] - 2026-11-10

### Changes

- Disable DEBUG by default; `--debug-log` enables test records in desktop and CLI. WARN and ERROR remain enabled; INFO covers key scenario, object and kernel changes.
- Trace selected numeric inputs and outputs of kernel-state queries without logging arbitrary parameters or secrets.

### Validation

- Regression tests cover the DEBUG switch, retained warnings, kernel-query inputs and failures, and exclusion of sensitive parameters.

### Limitations

- Function-wide tracing is incomplete; multiple lower-level crates lack a shared logging interface. See runtime diagnostics.

## [0.1.52] - 2026-11-10

### Changes

- Split logs into `logs/debug`, `logs/info`, `logs/warn`, and `logs/error` beside the executable; DEBUG records core function names, epochs, body positions and representative trajectory samples.
- Stop treating per-frame UI state reads as commands or reporting the absence of a scenario as repeated errors. Record managed-kernel load success and categorized missing-file, permission, verification and loading failures with digests, without user directories.

### Validation

- Regression tests cover repeated UI reads and missing-kernel diagnostics; the actual application log is checked as documented.

### Limitations

- Error categories do not yet cover every failure detail; WASM, lighting, crashes and per-sample trajectory provenance remain incomplete.

## [0.1.51] - 2026-11-10

### Changes

- Write logs to `logs` beside the executable, removing environment-variable and user-directory fallbacks; each structured record has a DEBUG, INFO, WARN or ERROR level.

### Validation

- Regression tests cover the executable-relative directory and all four severity levels.

### Limitations

- The desktop application cannot create logs or start if its installation directory is not writable. Logging coverage gaps remain; see the diagnostics documentation.

## [0.1.50] - 2026-11-10

### Changes

- Store scenario and orbit initial epochs as integer TAI seconds and nanoseconds; project schema 11 rejects older formats. Commands accept UTC text, exact decimal TAI text or seconds/nanoseconds objects, rejecting lossy JSON floating-point epochs.
- Record structured reasons and scene identity when headless or control screenshots reject incompatible celestial sources.
- Engine, diagnostics and caches use exact epochs; TLE propagation subtracts epochs before converting the duration to floating point. SPK scene states and trajectories derive ET from an external LSK with leap-table and SHA-256 verification; the CLI accepts verified text kernels.

### Validation

- Tests cover historical leap seconds, the UTC freeze boundary, TT/GPS scales, nanosecond persistence and TLE durations, a published NAIF ET example, and real NAIF LSK loading and integrity checks.

### Limitations

- Time is not yet unified: frames, analytic ephemerides, parts of propagation and rendering still use old floating-point epochs, and non-Earth attitude still uses the old single-term TDB approximation. UTC retains a built-in leap table. Physical model accuracy and range, EOP provenance and CCSDS time codes need further validation; see the [time plan](time-system-plan.md). Diagnostics still have coverage gaps, documented in [runtime diagnostics](diagnostics.md).

## [0.1.49] - 2026-11-10

### Changes

- Add local structured desktop and CLI diagnostics for command results, kernel identities, body states, trajectory sampling and unavailable scene content, without command parameters, paths, secrets or project object names.
- Guard background trajectory caches and control screenshots with scenario identity, revision and kernel generation so replacing a scenario at the same epoch does not reuse stale results. Correct conflicting old-project compatibility requirements in the plan.

### Validation

- Engine regression tests cover parameter privacy, rotation and scenario replacement at the same epoch; UI cache coverage checks retry-throttle invalidation after replacement.

### Limitations

- Natural-satellite source identities are aggregated across each track, not proven per sample. Diagnostics do not yet cover every background load, render, WASM, illumination and crash path. Old sessions are not removed automatically. Unified coordinate scaling, numerical certification and accurate solar illumination remain incomplete.

## [0.1.48] - 2026-11-10

### Changes

- Local body views prioritize only coordinate-scale notices relevant to their focus. Solar-system and galactic overviews retain a bounded global summary, leaving room for local trajectory information.

### Validation

- Tests cover Saturn, Earth/Moon and global focus, ordinary trajectory notes, and bounded summaries for many unavailable bodies. Run the workspace quality gate and inspect the actual view.

### Limitations

- The global summary lists a bounded number of bodies and reports the remaining count. Complete coordinate-scale conversion, illumination and source chains remain open; see the preceding records and implementation plan.

## [0.1.47] - 2026-11-10

### Changes

- Remove the unscaled re-anchoring of analytic children and non-Earth local facilities onto SPK parents. Missing a demonstrably compatible data chain reports unavailable. Pure analytic states remain marked unverified; the geocentric Earth origin remains an identity.
- Carry the missing-data reason as a structured scene notice to 2D, 3D and localized interfaces. Reject screenshots before writing when the notice cannot be faithfully represented in the export.

### Validation

- Regression tests cover rejection of analytic-child/SPK-parent mixing, complete kernel chains and analytic-only paths, Earth-local objects, localized notices and preservation of existing screenshot files. Run the complete workspace quality gate and inspect the actual UI.

### Limitations

- This stage removes identified mixed fallbacks; it does not establish a complete scene coordinate-scale contract or a GCRS/BCRS transformation. Solar-system views, illumination and per-sample natural-satellite provenance remain open. See preceding entries for other limitations.

## [0.1.46] - 2026-11-09

### Changes

- Orbital elements and external PCK GM bindings require separate explicit user-declared dynamics conventions; missing or incompatible declarations are rejected. Project schema 10 rejects older schemas without overwriting the original file.
- Add TDB/TAI elapsed-time conversion using the existing single-term approximation and convert velocity bases at applicable SPK state boundaries; raw SPK queries by ET retain velocities per TDB second. Paths requiring unimplemented coordinate-scale transformations report unavailable.

### Validation

- Use independent time-formula references, synthetic SPKs and orbit vectors to check elapsed time, velocity bases, source conventions, rejected paths and preservation of old files; run the full workspace quality gate and inspect the UI.

### Limitations

- TDB conversion uses a single-term approximation whose physical accuracy and valid date range have not been independently measured. A user-declared GM convention does not establish source authority. Full relativistic GCRS/BCRS conversion is not implemented. General mission states do not yet carry coordinate scale, so general state, mission views and related exports for TDB elements and SPK spacecraft are unavailable. Natural-satellite SPK navigation retains its own data path.
- Natural-satellite tracks currently identify source paths but do not carry the hash used for every sample in view data. Solar-system and other views may still show SPK bodies together with geocentric mission objects without a completed coordinate-scale conversion or isolation; their combined precision is not verified. The architecture and reproducible provenance remain open.
- Old-schema projects cannot be opened directly. Non-Earth access, solar illumination accuracy and other open work remain in the implementation plan.

## [0.1.45] - 2026-11-09

### Changes

- The GUI can verify and load a user-supplied SPK path and SHA-256 in the background without holding the engine lock. The completed request shows the path and digest supplied for it and states that matching content does not establish publisher identity.
- Background tasks commit through `kernel.load`; a changed kernel set, wrong hash or exceeded budget rejects the commit without changing priority. The control channel uses the same flow with bounded concurrent verification.
- Add the next acceptance gate for orbital-element dynamics time scales: GM and elements require separate declared conventions; unknown or incompatible conventions must not be inferred.

### Validation

- Tests cover background work and UI responsiveness, stale requests, wrong hashes, source notices, concurrency limits and unchanged kernels after failure; run the full workspace quality gate and inspect the actual application.

### Limitations

- Web does not yet support background manual SPK loading. A hash does not prove the publisher, and the path may later point to a different file. Dynamics time scales and their velocity and period conversions are not yet implemented; element-orbit exports and other limitations remain open as recorded below.

## [0.1.44] - 2026-11-09

### Changes

- Refresh the kernel panel when the background kernel set changes, avoiding an empty list after trajectories begin using a loaded kernel.

### Validation

- Simulate background installation of a verified SPK and check that the panel updates from empty to the actual kernel without refreshing repeatedly when the set is unchanged.

### Limitations

- A running older Windows program cannot be forcibly replaced; a later build removes its executable after it exits. Other open limitations are listed under 0.1.43.

## [0.1.43] - 2026-11-09

### Changes

- Orbital elements use an explicitly bound external text PCK host gravitational parameter. The binding records its NAIF ID, variable, path, SHA-256 and value. The caller provides the expected hash; matching bytes establish content identity, not publisher identity.
- A calculation, report or sampling batch shares one verified parameter snapshot, and independent operations verify again. Managed SPK queries authenticate the blocks they read to detect in-place changes.
- Manual SPK loading requires an expected SHA-256 and verifies the same open file handle. Meta-kernels are read as metadata without implicitly loading children. Non-SPK binary kernel reads have a memory limit; the CLI checks actual file types and preserves load order.
- DAF summary chains are checked for cycles and bounded by record and total summary counts. A session limits kernel count and estimated resource weight, preserving the existing set on rejection.
- Project schema 9 stores parameter bindings and rejects schemas 1–8 without changing the original file.

### Validation

- Synthetic orbit, PCK and SPK tests cover bindings, source conflicts, modified data, host-relative states, reports and snapshots; external NAIF data also checks selected constants and ephemerides.
- Run the workspace quality gate and inspect the versioned native application and external language resources.

### Limitations

- Moving a gravitational-parameter file requires rebinding it; a hash does not establish NASA authorship. Scenarios do not yet pin all kernel sources, and analytic host-state accuracy remains unverified. Element orbits use a two-body approximation and TAI time differences; their consistency and error relative to the selected GM source's time scale have not been independently verified.
- Old-schema projects cannot be opened directly. Element-orbit UI PNG, batch-track and chart exports are unavailable. Manual SPK loading is unavailable in the UI; CLI queries run in a separate session. Non-Earth access, solar illumination accuracy, localization of dynamic notices and cross-platform acceptance remain open.

## [0.1.42] - 2026-11-09

### Changes

- Satellites use mutually exclusive TLE, orbital-elements or SPK sources. Propagator and HPOP configuration belong to TLE sources; synthetic non-Earth TLEs, placeholder propagators and obsolete state fallbacks are removed. SPK-only satellites no longer expose fabricated orbital summaries.
- Orbital elements require an explicit host, TAI epoch, ICRF frame and individual values. Unknown fields, conflicting sources and implicit host changes are rejected; new UI text is loaded from external language resources.
- Validate the complete scenario against the new format before saving, preventing projects with conflicting sources or hosts from replacing readable files.
- Project schema 8 uses a single tagged `orbitSource`; versions 1–7 are rejected without modifying the original file and are no longer automatically migrated.

### Validation

- Tests cover the three sources, Earth SPK, rejected conflicts and invalid inputs, element epoch/frame, and unchanged files after rejecting older schemas; external DE440s and SAT441 check Saturn satellite states and trajectories.
- Verify required orbital-element inputs and the eight external language catalogs, and run the full workspace quality gate.

### Limitations

- Element propagation is unavailable for all hosts until a verified host-body GM is bound. SPK and Earth TLE states continue to use their own sources. Old-schema projects cannot be opened directly and no conversion tool is currently provided.
- Scenario files do not yet bind kernel identity and hashes; dynamic English trajectory notices are not fully localized, and time and illumination accuracy require independent verification.

## [0.1.41] - 2026-11-09

### Changes

- Manage DE440s, MAR099, JUP365 and SAT441 with an external catalog and file SHA-256. The native UI verifies and loads files in the background for the focused body, reporting missing files and failed hashes. Command-line screenshots use the same catalog, replacing filename-based kernel guesses.
- Reject access calculations for non-Earth hosted objects and sensors instead of applying Earth ECEF geometry to them.
- Refocus a natural satellite when its missing ephemeris finishes loading. Managed kernel priority is deterministic by path; manually loaded kernels retain higher priority.
- Clear trajectory sampling throttles when the kernel set changes, avoiding missing paths after loading; retry verification when a missing or changed file appears.

### Validation

- Synthetic SPK tests cover file hashes, isolated preparation and deterministic priority; external DE440s and SAT441 exercise switching focus from Earth to Titan. Access tests cover mixed hosts, sensors and tracking targets.
- Inspect the native Saturn view using external real kernels without a `--kernels` argument.

### Limitations

- The automatic catalog currently covers the planetary base and Mars, Jupiter and Saturn satellite kernels; other systems require verified data. Manually loaded kernels can override managed kernels, and scenario files do not yet pin kernel and constant provenance. Non-Earth access is not implemented.

## [0.1.40] - 2026-11-09

### Changes

- Sample host-relative SPK trajectories from shared engine states and split at coverage gaps. The host-centered 2D view and 3D scene share those samples without joining missing data. The sample window is estimated from instantaneous motion and is not an exact orbital period.
- Correct SPK type 2 velocity using the derivative of its Chebyshev position; expose text PCK constants with per-field source and actual file SHA-256.
- Use `nmi` for nautical miles and reject the ambiguous `nm` spelling; older project files containing that unit need correction.

### Validation

- Synthetic kernels exercise coverage gaps, priority and provenance; external DE440s, SAT441 and PCK files check velocity, trajectories and constants. The trajectory cache and 2D projection are tested separately.
- Engine, scenario, renderer, UI and control-channel tests pass with temporary files inside the project.

### Limitations

- PCK constants are not yet connected to all dynamics and display paths; hashes record actual inputs but are not checked against a trusted manifest. Kernel coverage, sample windows and non-Earth fixed-frame orientation depend on available data; background trajectory sampling is unavailable on WASM.

## [0.1.39] - 2026-11-09

### Changes

- Select each target's highest-priority covering SPK segment according to NAIF before composing cross-kernel states. State and trajectory queries report their contributing kernel list; explicit segment listings retain individual sources.
- Remove the UI's separate SPK segment selection, interpolation and center-chain reconstruction. The UI and 3D scene consume the same engine states at the same epoch, advancing time before querying during playback.

### Validation

- Synthetic SPK tests cover later-loaded kernels, later segments, masking across different centers and coverage boundaries, and exercise cross-kernel state and trajectory commands. Local NASA DE440s/SAT441 data verify that Titan's state relative to Saturn and sampled trajectory agree with the scene.

### Limitations

- Multi-body 2D and displayed natural-satellite orbit lines remain unfinished. Composed trajectories without a direct segment require explicit start and stop times. Full body parameter and numerical accuracy certification remains incomplete.

## [0.1.38] - 2026-11-09

### Changes

- Find and validate separate Korean and Japanese system fallback fonts; a Chinese face is no longer assumed to cover Hangul. Fonts remain system or external resources.
- Until multi-body 2D views are implemented, report a non-Earth map as unavailable instead of displaying Earth's imagery, ground objects or access links. PNG output also omits the Earth map.

### Validation

- Reproduce missing Korean glyphs, then check representative Korean, Japanese and Chinese glyphs and inspect a Korean UI screenshot. Add a regression test excluding Earth imagery and geometry from a non-Earth map.

### Limitations

- Actual multi-body 2D views and natural-satellite SPK trajectories remain unfinished. Coverage depends on installed external fonts; macOS, Linux, Web and all glyphs have not been validated at runtime.

## [0.1.37] - 2026-11-09

### Changes

- Convert the scenario TAI time to J2000 TDB seconds for the default SPK trajectory start. Report a scenario outside kernel coverage instead of silently substituting the coverage start.
- Record the respective roles of NAIF, CCSDS, IERS and SI, and the remaining implementation and acceptance order for actual trajectories, multi-body 2D, parameters and units.

### Validation

- A synthetic SPK near J2000 reproduces the previously incorrect default start and verifies the corrected scenario epoch; check out-of-coverage and explicit starts and run the CLI trajectory test.

### Limitations

- Actual natural-satellite trajectories, multi-body 2D and source verification of all body parameters remain unfinished. This change does not newly certify TDB conversion accuracy.

## [0.1.36] - 2026-11-09

### Changes

- Make the scenario tree, properties and tools, and time/status movable and resizable windows that start closed and can be toggled from the top toolbar, View menu, or command palette. Tool menu actions open their corresponding page.

### Validation

- Test the initial state and independent window toggles, as well as tools, access and report pages; inspect Chinese screenshots of the default canvas and tools window.

### Limitations

- Multi-body 2D views and natural-satellite trajectories from real SPK data are not yet implemented. Existing body parameters, time and units still require source and accuracy verification.

## [0.1.35] - 2026-11-09

### Changes

- Remove the obsolete switch that disabled system fonts and check glyph coverage before selecting a Chinese fallback face.

### Validation

- Reproduce and verify the missing Chinese fallback with the old switch in an isolated process; check Chinese font selection and external font manifests.

### Limitations

- A usable external or system font is still required. The switch's actual state in the reported screenshot is unknown, and cross-platform glyph coverage for all languages remains unverified.

## [0.1.34] - 2026-11-09

### Changes

- Restore visible planetary orbit previews when zooming with a planet as the camera focus; orbit visibility no longer depends on the focus name.
- Clip line segments to the viewport and near plane before expansion to avoid oversized screen geometry at close range. Local builds retain and report an older executable while it is running and retry cleanup on the next build.

### Validation

- Tests cover zoomed-out views focused on all eight planets, other visible orbits, close Saturn views, viewport boundaries and near-plane clipping; full `cargo xtask ci` and a versioned local build.

### Limitations

- Planetary paths remain sourced low-precision analytic previews; a single loaded SPK position does not yet produce a real SPK trajectory. An older Windows executable cannot be removed while running.

## [0.1.33] - 2026-11-09

### Changes

- Move all eight language catalogues and the 3D WGSL shader to separate runtime `assets/` resources, reporting missing, invalid or oversized files; Windows/Linux packaging stages these files and Web loads them asynchronously from the same origin.
- Add an on-demand script for four NASA/NAIF SPKs with bounded size and pinned SHA-256, verifying rather than overwriting existing files. Load the planetary base together with selected subsystem kernels.

### Validation

- Tests cover custom external roots, missing and damaged files, size limits and real SAT441/DE440s loading; four local kernels match NASA MD5 lists and pinned SHA-256; full `cargo xtask ci` and a versioned local build.

### Limitations

- Direct NASA connections timed out, so transfer was not exercised; Web same-origin loading compiled but was not browser-tested. English source keys and framework default fonts remain in program/dependencies, so full externalization is incomplete; SPK trajectory previews and accuracy validation remain open.

## [0.1.32] - 2026-11-09

### Changes

- Fix truncated Saturn, Uranus and Neptune tracks in the solar-system overview by choosing a full-period preview window containing the current epoch and staying within the JPL analytic fit's validity interval.
- Identify the preview as approximate historical/predicted states over about one orbital period, not a high-precision ephemeris or strictly closed instantaneous orbit.

### Validation

- Reproduced the missing 2026 tracks; tested all eight planetary previews, the 2049 boundary, model validity and invalid inputs; full `cargo xtask ci` and a versioned local build.

### Limitations

- Analytic previews remain low-accuracy approximations, not observed tracks; precision positions and mission analysis still require suitable, validated ephemerides.

## [0.1.31] - 2026-11-09

### Changes

- Replace invented sample ISS and GPS elements with CelesTrak historical TLE snapshots dated 2026-11-08, mark the epoch in scenario names, and require explicit orbital data when creating an Earth satellite.
- Correct mixed degree/radian units in subpoints and access geometry: subpoints expose degrees and local-frame transforms consume radians.

### Validation

- Regression tests cover source data and scenario epoch, TLE checksums, rejection of empty input and interactive workflows; full `cargo xtask ci` and a versioned local build.

### Limitations

- SGP4 predicts from historical elements rather than live observations; demo ground stations, sensors and targets remain example configurations. Body parameters, solar-light accuracy and remaining illustrative displays remain under audit.

## [0.1.30] - 2026-11-09

### Changes

- Suppress a planet's heliocentric path in its local view and adaptively subdivide planetary tracks by projected error; report missing samples and exhausted refinement budgets.
- Remove unsourced circular natural-satellite and dwarf-planet orbits and 22 invented surface textures; report unavailable data unless a reliable ephemeris is loaded. Restrict JPL planetary fits to 1800–2050.

### Validation

- Regression tests cover the local Saturn view, trajectory subdivision and gaps, unavailable ephemerides, texture resources and fit validity; full `cargo xtask ci` and a versioned local build.

### Limitations

- Analytic planet positions remain low-accuracy approximations; Earth–Moon barycenter versus geocenter and actual errors remain independently unverified. Real satellite trajectories require the corresponding SPK. Sample TLEs, catalog parameters and other illustrative displays still require audit.

## [0.1.29] - 2026-11-09

### Changes

- Add equatorial and polar reference radii for the eight planets using NASA/NAIF IAU data, retaining WGS84 for Earth. The 3D surface, non-Earth ground objects and default near-circular orbit share these reference shapes.

### Validation

- Eight-planet constants, Saturn equatorial and polar height, and ground-object/rendered-surface consistency tests; full `cargo xtask ci` and a versioned local build.

### Limitations

- Gas-planet ellipsoids are reference shapes; masses, gravitational parameters, natural-satellite triaxial shapes and attitudes still need individual verification. This does not establish validation of all celestial parameters.

## [0.1.28] - 2026-11-09

### Changes

- Add a WebGPU/WGSL dielectric GGX PBR foundation for celestial surfaces, computing reflection per pixel from surface normals, Sun direction and viewing direction, with sRGB texture decoding before filtering.

### Validation

- Material inputs, day/night geometry, GPU illumination and transparent-depth tests, offscreen Earth and Saturn inspection, full `cargo xtask ci` and a versioned local build.

### Limitations

- Uniform roughness, nonmetal reflection and ambient light are illustrative; measured material maps, linear-space transparent blending, calibrated solar irradiance, eclipses and atmospheric scattering are not implemented. Screen appearance is not a panel-power calculation.

## [0.1.27] - 2026-11-09

### Changes

- Apply a licensed external radial image texture to Saturn's rings while retaining the main ring boundaries and Cassini division. Render transparent rings in a separate depth-tested, non-depth-writing pass.
- Stage PNG celestial resources in local and Windows/Linux packaging; record source, licence, original hash and resizing.

### Validation

- Ring radii, texture coordinates and transparent-depth GPU regression tests, visual offscreen inspection, full `cargo xtask ci` and versioned local build.

### Limitations

- Radial texture mapping and ring lighting remain visual approximations; PBR, measured ring-particle parameters and panel analysis remain unfinished.

## [0.1.26] - 2026-11-09

### Changes

- Correct fractional UTC/TAI conversion, historical leap-second round trips and invalid leap-second validation; reject UTC before the supported 1972 data table.
- Correct the 32-second J2000/Earth-rotation/SPICE reference offset, planetary rotation epoch and pole matrix order; Earth body-fixed coordinates use the shared frame chain.

### Validation

- Regression tests for fractional seconds, real and invalid leap seconds, UTC J2000, SPICE time, Mars pole and the Earth frame chain; full `cargo xtask ci` and versioned local build.

### Limitations

- Errors of the analytical solar ephemeris, approximate TDB and truncated planetary attitude models remain unmeasured against authoritative ephemerides; default EOP is not an observation. Panel analysis and PBR remain to be implemented.

## [0.1.25] - 2026-11-09

### Changes

- Add same-frame, same-epoch geometric Sun direction and incidence calculations that reject invalid or degenerate vectors; body and Saturn-ring rendering no longer invents a light direction when the Sun position is unavailable.
- Record the present time, body-parameter, solar shadow and PBR limitations, references and validation plan.

### Validation

- Geometric axis cases, translation invariance, invalid input and day/night hemisphere regression tests; full `cargo xtask ci` and versioned local build.

### Limitations

- Default solar ephemeris error has not been independently measured; geometric functions exclude light time, aberration, eclipse and power modelling, so panel-analysis accuracy is not claimed. PBR and an observed Saturn-ring texture remain unimplemented.

## [0.1.24] - 2026-11-09

### Changes

- Add a local Windows build workflow with the workspace version in the executable and directory names. After verifying the new binary, remove older executables managed by the workflow and the Cargo release cache while preserving user resources.

### Validation

- Run the local build script and verify the reported version, external resources and old executable cleanup; full `cargo xtask ci`.

### Limitations

- Cargo still names transient intermediate outputs; equivalent local build workflows for other platforms are not yet implemented.

## [0.1.23] - 2026-11-09

### Changes

- Replace code-drawn interface icons with external Lucide assets from the ArtCraft icon family. Use the original albatross for the native window, welcome screen and About window; Windows and Linux packages stage the resource files and their licence separately.

### Validation

- Icon and albatross loading tests, path validation, native welcome screenshot, and full `cargo xtask ci`.

### Limitations

- Browser resource loading and a macOS distribution have not been runtime verified; the Windows executable's static Explorer icon is not set, while its running window uses the albatross.

## [0.1.22] - 2026-11-09

### Changes

- Move the owner's galaxy overview to the external `assets/user/milky_way.png` resource. Native and Web use the same resource layout; the program no longer searches the project or executable root. The user file is Git-ignored and not automatically packaged.

### Validation

- A native integration test verifies the configured resource directory and rejection of the old root path; the moved image retained its SHA-256 and the galaxy offscreen image was inspected. Full `cargo xtask ci` passed.

### Limitations

- The owner's image source and SPDX licence remain unconfirmed, so it is not a redistributable project asset; browser runtime loading still needs validation.

## [0.1.21] - 2026-11-09

### Changes

- Draw Saturn's principal C, B and A rings with the Cassini division in the body-fixed equatorial plane, using the same depth buffer as the planet; the default view fits the rings. Ring radii follow NASA data; colors and opacity are illustrative.
- Color the eight major planets' analytic preview tracks using their body colors; unavailable kernel trajectories remain explicitly unavailable.

### Validation

- Tests cover Saturn's equatorial plane, ring boundaries and default framing, and planet orbit colors. A native offscreen image was inspected and full `cargo xtask ci` passed.

### Limitations

- Fine ring structures, shadows and measured textures are not yet modeled; this does not affect mission dynamics.

## [0.1.20] - 2026-11-09

### Changes

- Represent body attitude as explicitly available or unavailable instead of silently substituting identity; report unavailable body-fixed cameras and fixed-boresight sensors.
- Draw bodies lacking attitude as plain spheres without oriented textures or grids; position-tracking sensors continue using resolved positions.

### Validation

- Regression tests first reproduced Titan's absent attitude being treated as a valid body-fixed frame and textured surface; they now cover explicit errors, unoriented spheres, asymmetric-shape rejection and sensor behavior.
- Targeted rendering tests, full `cargo xtask ci` and offscreen image checks passed.

### Limitations

- Attitude models and measured surface textures remain unavailable for most natural satellites; this iteration does not supply or infer those data.

## [0.1.19] - 2026-11-09

### Changes

- Bound the local AI HTTP test server's wait for a connection so the quality gate cannot hang indefinitely when the client never connects. The timeout test now checks that the server actually received the request.

### Validation

- The no-client regression initially timed out and now completes; AI tests and the full `cargo xtask ci` passed.

### Limitations

- This stabilizes a test fixture; it does not change AI's disabled-by-default, consent or network behavior.

## [0.1.18] - 2026-11-09

### Changes

- Remove unused legacy software Earth/planet 3D scene construction, separate frame conversion, orbit, picking and globe-shading paths. The 2D map and unified GPU 3D pipeline continue to consume explicit states.
- Remove primitives and scene options used only by the legacy renderer, retaining shared sensor-direction calculations. Update the audit documents to reflect the current state.

### Validation

- Preserve 2D object, sensor, access, image and PNG export tests; add a unified 3D camera and Earth-attitude check using scenario EOP.
- Targeted rendering and UI tests passed; a 2D offscreen map was generated and inspected, and the full `cargo xtask ci` passed.

### Limitations

- SPK body trajectory sampling, full cross-interface state consistency and provenance/accuracy labels remain to be validated. Removing the legacy renderer does not complete all P1/P2 acceptance.

## [0.1.17] - 2026-11-09

### Changes

- Stop presenting an analytic preview as the trajectory of a body resolved from an SPK kernel; the 3D view reports the kernel orbit preview as unavailable.
- Remove the obsolete independent software solar-system drawing and picking API; keep preview sampling periods in the unified 3D pipeline.

### Validation

- A regression first reproduced an analytic track on a kernel body and passes after the fix; a unified 3D test checks that all eight planet anchors share the world state and camera.
- Full `cargo xtask ci` and native rendering tests passed.

### Limitations

- Kernel orbit sampling is not implemented in this iteration. The old software Earth/planet 3D builder still needs removal; the 2D map and unified GPU 3D pipeline remain.

## [0.1.16] - 2026-11-09

### Changes

- Load celestial textures from external resources; native packages stage textures and attribution separately. Web loads same-origin files asynchronously with loading/error states.
- Read optional craft-fonts externally at runtime instead of embedding them during compilation; retain system and UI framework basic font fallbacks.
- Remove unavailable texture references and the old procedural galaxy overview; report missing surface textures explicitly.

### Validation

- Render tests cover resource names, missing, invalid and oversized images and all declared textures; font tests cover valid, invalid and escaping paths.
- `cargo xtask ci` passed, including clippy, tests, WASM, asset and documentation checks. A Windows local package rendered using external resources and reported missing resources.
- The Windows app decreased from 22.10 MiB to 20.95 MiB and CLI from 15.05 MiB to 13.80 MiB; 33 external textures total 1.22 MiB. These are local default release builds and other platforms may differ.

### Limitations

- Browser runtime loading is not yet verified; Web does not yet load external craft-fonts and retains the framework's basic fonts. Some moon textures are illustrative rather than observed and need replacement with reliable data. The user's galaxy image is not automatically packaged.

## [0.1.15] - 2026-11-09

### Changes

- The 2D map, picking, access links and export now use explicit mission and Sun state queries; non-Earth hosts are not projected as Earth coordinates.
- Remove the invented fixed-scale sensor footprint, unused direction map and old 3D demonstration; the map shows sensor positions and reports unavailable footprints.
- Split ground tracks at the map seam and do not connect missing samples; SPK ground tracks without a trustworthy period are explicitly unavailable.
- Disable debug information and incremental caches by default for development/tests; retain default release optimization and panic unwinding. Add storage and opt-in debugging guidance.

### Validation

- Tests cover selected SPK state, incorrect hosts, missing samples, sensor notices and the map seam; render and UI targeted tests pass, and an offscreen 2D PNG was generated and inspected.
- Full `cargo xtask ci`: 567 passed, 7 ignored, including WASM, layering and knowledge checks. One clean Windows build used 2.53 GiB for development artifacts and 0.15 GiB for WASM checks; sizes vary by toolchain and build variants.
- Compared default and size-optimized release configurations from the same source; the latter slowed one orbit-propagation sample, so default optimization was retained. The default Windows release application ran and rendered offscreen.

### Limitations

- Physical sensor ground coverage and SPK ground tracks remain unavailable. The old software 3D builder still needs removal; complete provenance/accuracy and non-Earth fixed analysis remain outstanding. Disabling incremental compilation may slow rebuilds; release size and performance need platform-specific measurement.

## [0.1.14] - 2026-11-09

### Changes

- Remove the old 3D snapshot entry point, its independent propagation, automatic rebasing and object-position override tables; 3D callers must supply mission and host states explicitly.
- Remove the scene bypass that serialized spacecraft states to JSON and extracted positions again. Malformed body kernels no longer silently fall back to analytic 3D scenes; UI and export report the error.

### Validation

- A regression first reproduced the legacy erroneous rebase; after migration, inconsistent host states do not render incorrect positions and malformed kernels do not silently fall back. Existing 3D and UI tests pass.
- Generated and inspected a 3D offscreen PNG to confirm the scene still renders after cleanup.
- Full `cargo xtask ci`: 565 passed, 7 ignored, including WASM, layering and knowledge checks.

### Limitations

- Cleanup is incomplete: the old software 3D builder and 2D map still calculate states independently. Migrate actual 2D callers first, then delete unneeded legacy paths; this removal does not claim the repository is entirely free of old defects.

## [0.1.13] - 2026-11-09

### Changes

- Correct elliptical orbit propagation that treated the initial true anomaly as a mean anomaly: convert through eccentric and mean anomaly before advancing in time.
- Keep Kepler iteration inside a root bracket to avoid high-eccentricity divergence; return errors for unrepresentable orbit parameters.
- A natural satellite with a direct geocentric SPK state can host a user-defined orbit; the engine composes the kernel host state and host-relative orbit and still rejects missing kernels.

### Validation

- Independent conic equations verify initial positions in multiple quadrants and eccentricities up to 0.999, and propagation from the specified true anomaly to apoapsis; Kepler residuals are checked up to eccentricity 0.999999 along with invalid input. The angular relationships follow [JPL Mission Planning Guide, Chapter 7](https://spsweb.fltops.jpl.nasa.gov/portaldataops/mpg/MPG_Docs/MPG%20Book/Release/Chapter7-OrbitalMechanics.pdf), Eqs. 7-49–51.
- A synthetic Phobos kernel compares circular-orbit position/velocity, command, report and scene host, and verifies missing kernels and Earth-fixed requests are rejected.
- Full `cargo xtask ci`: 564 passed, 7 ignored, including WASM, layering and knowledge checks.

### Limitations

- The natural-satellite host SPK must currently resolve to Earth in the kernel graph; body-fixed surface facilities and non-Earth fixed access are outside this iteration. Schematic catalog orbits are still not mission ephemerides; SPK track lines and complete provenance/accuracy labels remain.

## [0.1.12] - 2026-11-09

### Changes

- Geocentric mission states compose analytic and kernel states along a bounded host chain: an ancestor kernel's position and velocity propagate to analytic planets and their spacecraft. SPK spacecraft can use this mixed host state.
- SPK `parentSource` is labeled `mixed` in this case; without kernels the existing analytic states remain in use.

### Validation

- A synthetic Sun kernel checks Mars, analytic spacecraft and SPK spacecraft positions, velocities and source labels at two epochs; host and existing SPK tests pass.
- Full `cargo xtask ci`: 562 passed, 7 ignored, including WASM, layering and knowledge checks.

### Limitations

- Composition is limited to hosts with existing analytic mission states; natural moons without those states remain unavailable and schematic catalog orbits are not treated as mission data. Heliocentric source convergence, full accuracy labels and SPK track lines remain.

## [0.1.11] - 2026-11-09

### Changes

- The GUI 3D scene and CLI/control PNG use engine mission states and host states at each sample epoch; tracks are drawn around the current host without a second translation.
- 3D state resolution rejects wrong frames, wrong hosts and mismatches between displayed and mission host positions; missing track samples are not bridged and the scene reports unavailability.

### Validation

- Compare scene objects with engine states at two epochs; a synthetic moving host verifies all track samples and coordinate composition, including wrong frames, hosts and missing states.
- Generated and visually inspected an offscreen 3D PNG through the CLI.
- Full `cargo xtask ci`: 561 passed, 7 ignored, including WASM, layering and knowledge checks.

### Limitations

- P1 is incomplete: the legacy scene interface and 2D path still calculate independently; indirect host chains, heliocentric states, provenance/accuracy and SPK track lines remain. Objects are hidden with a notice when host positions disagree.

## [0.1.10] - 2026-11-09

### Changes

- Geocentric ICRF states for analytically propagated non-Earth spacecraft and surface objects use the loaded host SPK position and velocity. Missing host segments retain the existing analytic ephemeris; kernel read and numerical errors are returned.

### Validation

- A synthetic Mars kernel checks spacecraft and facility position and velocity at two epochs and compares command output with the scene host position; no kernel preserves the analytic result, while a malformed host state returns an error.
- Full `cargo xtask ci`: 558 passed, 7 ignored, including WASM, layering and knowledge checks.

### Limitations

- This covers hosts the kernel graph can resolve to Earth; missing segments retain the analytic ephemeris. Indirect catalog hosts, heliocentric states, complete provenance and rendering convergence remain P1 work.

## [0.1.9] - 2026-11-09

### Changes

- Introduce kernel-aware mission-state queries; satellite state, tracks, sensors, access sampling and orbit reports can share the selected SPK and return errors for missing targets.
- Access and reporting consume a shared state resolver and reject wrong frames or non-finite states; Earth-fixed velocity transforms use the same epoch's position/velocity and frame transforms.
- Earth-hosted SPK `object.state` supports geocentric Earth-fixed frames; host-relative SPK output is explicitly labeled ICRF.

### Validation

- Synthetic SPK regressions compare command results, 11 report samples, access windows, sensors, tracks, missing targets, coverage boundaries, and stationary/moving Earth-fixed velocity; incorrect frames and non-finite states are rejected.
- Full `cargo xtask ci`: 556 passed, 7 ignored, including WASM, layering and knowledge checks.

### Limitations

- This is part of P1: rendering still propagates/rebases independently; identity migration and complete source/accuracy labeling remain. Non-Earth Earth-fixed access, SPK body-fixed output and heliocentric/barycentric states for SPK sensors remain unavailable.
- Earth-fixed velocity uses ±0.5 s linearized transformations around the selected state. The synthetic comparison tolerance is 1 mm/s; it does not establish full mission accuracy.

## [0.1.8] - 2026-11-09

### Changes

- Scenario calculations no longer silently fall back to stored TLE/orbital elements for an SPK-selected satellite or its sensors; they report that a kernel-aware service is required.
- Access and orbit reports no longer emit results from the wrong source; reports retain the underlying state failure for a clear SPK diagnostic.

### Validation

- Regression tests reproduced the erroneous fallback and lost report diagnostic before verifying rejection for satellites, sensors, access and reports.
- Full `cargo xtask ci`: 552 passed, 7 ignored, including WASM, layering and knowledge-pack checks.

### Limitations

- This iteration prevents incorrect results; access and reports do not yet consume available SPK states. The P1 unified state service and identity migration remain incomplete.

## [0.1.7] - 2026-11-09

### Changes

- Complete the [detailed design/roadmap review](design-review.md), correcting contradictory L0/knowledge dependencies, mixed M0–M17 states and current JSON versus proposed ZIP boundaries.
- Fix save failures deleting the previous project or another writer's staging file; isolate staging names per process and preserve existing data on replacement failure.
- Enforce real layering across 21 workspace packages and normal/dev/build/target/renamed edges; reject unknown packages and forbidden lower-layer GUI/GPU dependencies.
- Add L3 ai-api contracts and remove the engine's L4 HTTP dependency; GUI/CLI inject services and HTTP/privacy integration tests reside at L4. Embedded Engine HTTP callers must explicitly register a factory; default mock behavior remains.
- Include real WASM and generated knowledge/skills drift checks in CI; unknown/unimplemented tools now fail rather than print help with success. STK oracle parity remains explicitly unavailable.

### Validation

- Reproduce failing regressions for layer paths, implicit engine HTTP, both save-loss paths and unknown tools before fixes; use local synthetic HTTP servers for behavior/key privacy checks.
- Full `cargo xtask ci`: 550 passed, 7 ignored, including real WASM, knowledge/skills, layering, documentation and changelog checks; native GUI/CLI builds passed and both report 0.1.7.

### Limitations

- Shared mission-state services, identity compatibility migration and legacy 3D retirement retain P1/P2 acceptance. No format or numerical model changes this iteration.
- Local user imagery, real AI accounts, platform devices, signing and STK oracle measurements are outside this delivery.

## [0.1.6] - 2026-11-09

### Changes

- Establish the owner-approved [foundation-first project plan](project-plan.md): ownership, state contract, existing deviations, migration/retirement order and phased acceptance.
- Define PATCH for each verified internal iteration, MINOR for intermediate acceptance and MAJOR for major acceptance. Separate internal increments from publication.
- Implement `cargo xtask version bump patch|minor|major`, `version set` and bilingual `changelog --check`, integrated with the existing local CI entry; restore files on failed lock refresh.
- Align repository and documentation policies, removing changelog prohibitions and bugfix-only PATCH restrictions; mark old progress/parity tables as design baselines requiring reassessment.
- Accept Windows CRLF in generated mathlib documentation checks while continuing to reject actual catalog content drift.

### Validation

- Three regressions reproduced the old CLI's silent acceptance of invalid arguments before passing; tests cover increments, overflow, missing/duplicate/empty/drifting records, downgrade and lock rollback.
- `cargo xtask ci`: 543 passed, 7 ignored; render/UI WASM checks and native GUI/CLI builds passed.
- Actual CLI smoke checks accepted valid records and rejected invalid versions, reuse and unknown log options; key plan/policy/changelog link targets were verified.

### Limitations

- Planned migrations are not claimed complete. Ineffective layer checking, engine-to-AI inversion, incomplete state consolidation and absent WASM/parity/skills gates are tracked in P0/P1.
- Tooling compares bilingual versions/dates; semantic review, platform acceptance and publication require separate verification.

## [0.1.5] - 2026-11-09

### Changes

- Remove the directional sky from the galactic overview, clear exterior to black, use Sun color for the Solar System marker and group other-galaxy/Milky-Way-nebula names.
- Source commit: `85c2b76`. Retrospective record, not a publication claim.

### Validation

- Historical delivery: 534 passed, 7 ignored in full checks; render/UI WASM, window and PNG verification passed. Individual historical checkouts were not rerun this iteration.

## [0.1.4] - 2026-11-09

### Changes

- Replace generated galactic arms with local user `milky_way.png`, preserving the world plane and shared camera.
- Source commit: `a91946d`. The texture remains local user data, outside repository and release bundles.

### Validation

- Historical delivery: 532 passed, 7 ignored in full checks; WASM, window and offscreen image verification passed. Retrospective entry, not an individual rerun.

## [0.1.3] - 2026-11-09

### Changes

- Unify celestial navigation, mission epoch/host composition and depth-tested 3D rendering; GUI and native PNG share a rendering path.
- Source commit: `1fb75e2`. Shared presentation does not mean all business-state production already resides in the engine.

### Validation

- Git confirms version and commit; original delivery records contain historical testing/visual checks. No individual checkout rerun or retrospective numerical/platform certification is claimed here.

## [0.1.2] - 2026-11-08

### Changes

- Preserve and integrate scenario/satellite editors during Solar System browsing changes. Source commit: `10a4dd3`, retrospectively recorded.

### Validation

- `git show` confirms workspace version and commit content; original test results are not invented.

## [0.1.1] - 2026-11-08

### Changes

- Scenario/satellite editing, recent projects and tool localization. Source commit: `d89b0da`, retrospectively recorded.

### Validation

- `git show` confirms workspace version and commit content; original test results are not invented.

## [0.1.0] - 2026-11-08

### Changes

- Initial workspace and propagation/display/control vertical slice, followed by baseline development. Multiple commits shared this version; this does not establish acceptance of all targets.
- Historical reference range: `dcd2c5b` through `5a9d5d6`. Baseline summary, not a released-tag claim.

### Validation

- Git confirms the version and implementation exist; full product acceptance and STK numerical parity were not remeasured for this retrospective record.
