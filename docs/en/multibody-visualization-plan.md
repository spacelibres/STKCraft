# Multi-body visualization and standards: implementation plan

> 2026-11-09 · Consistent with the [project plan](project-plan.md): unify data and time before extending views.

## Data and standards boundaries

- [NAIF SPK](https://naif.jpl.nasa.gov/pub/naif/toolkit_docs/C/req/spk.html) supplies ephemeris states for an epoch, target, center and reference frame; [PCK](https://naif.jpl.nasa.gov/pub/naif/toolkit_docs/C/req/pck.html) can supply reference shapes, orientation and some physical constants. Kernel files, versions, coverage, hashes and models must be traceable. A catalog name does not imply available states or parameters.
- [CCSDS 502.0-B-3](https://ccsds.org/Pubs/502x0b3e1.pdf) specifies orbit exchange centers, frames, time systems, units and messages; it is not a complete planetary constants catalog. Reference frames and Earth orientation follow applicable [IERS conventions](https://www.iers.org/iers/en/dataproducts/conventions/conventions). Units are based on [SI](https://www.bipm.org/en/measurement-units); the internal contract is km, km/s, s, rad and TAI, with explicit conversions at input/output boundaries.
- Check built-in `BodyId`, `BodyCatalog` and kernel parameters individually, removing duplicates and values without demonstrable provenance. Parameters need source, version, units, validity and uncertainty where supplied. Unavailable or unverified parameters must not be used for mission calculations.

## Implementation order

1. **Time and kernel states.** Convert scenario TAI to SPICE J2000 TDB seconds for trajectory queries; report insufficient coverage. Add independent reference tests for cross-kernel state chains, time conversion, coverage, precedence, cache invalidation and external file integrity.
2. **Actual trajectories.** Sample SPK target states relative to their dynamical hosts through the same engine state service and epoch. Sampling windows require traceable justification and bounded cost. Show interval and source; split gaps without connecting unavailable data or inventing closed orbits from single positions.
3. **2D views.** A host-centered orbital-plane projection consumes the same states and trajectories as 3D. Retain surface maps separately only where body-fixed frames, reference ellipsoids and appropriate imagery are available. Identify object, origin, time, frame and units; report unavailable data without reusing Earth maps or coordinates.
4. **Parameters and units.** Read external PCK and other sourced data and verify constants; unify internal quantity types and display units across UI, commands, reports, project files and CCSDS boundaries. Validate constants and conversions against authoritative data and independent vectors, not appearance alone.
5. **Interaction and acceptance.** The 3D canvas starts without embedded side or bottom panels; windows open from toolbar, menu and commands and can move, resize and close. Verify empty scenarios, missing and loaded kernels, coverage boundaries, native/WASM and languages. Every completed small iteration gets a version increment, truthful validation record and versioned executable.

## 0.1.40 progress and remaining work

The engine now samples host-relative SPK trajectories, shared by the ICRF XY 2D view and 3D scene; the window is estimated from instantaneous motion and segment boundaries conservatively create gaps. Text PCK queries expose radii and GM with file hashes, and nautical miles use `nmi`. Local DE440s, SAT441 and PCK data were checked in part, and the Saturn 2D and 3D views inspected.

PCK constants are not yet integrated across dynamics, body surfaces and all displays; file hashes are not checked against a trusted manifest. Kernels require explicit loading: `--kernels` preloads the selected system and planetary base, and switching systems does not automatically load other satellite data. Background trajectory sampling is unavailable on the web; dense 2D labels may overlap. Time accuracy, solar illumination, all parameters, other platforms and all languages still require the individual validation above. This stage does not complete the plan.

## 0.1.41 progress

The native UI uses an external catalog to verify and load DE440s and the selected Mars, Jupiter or Saturn satellite kernel in the background as focus changes. It reports missing entries, missing files and hash mismatches; command-line screenshots use the same catalog. Manually loaded kernels take priority over managed kernels. Non-Earth access explicitly returns unavailable to prevent use of Earth geometry.

This replaces the 0.1.40 limitation that kernel loading always requires explicit selection. PCK dynamics, scenario kernel binding, verified data for other systems, Web support and remaining acceptance work remain open. Non-Earth orbits still contain synthetic TLE mirrors and state paths that bypass the shared service; these old designs must be removed while migrating propagation, reports, rendering and project format together.

## 0.1.42 progress

Satellite orbit sources are mutually exclusive; synthetic TLE mirrors and placeholder propagators have been removed. Project schema 8 uses tagged `orbitSource` and rejects older formats without modifying the original file. Elements explicitly carry their host, TAI epoch and ICRF frame; propagation is unavailable for all hosts until the host-body GM is bound and verified. TLE and SPK states continue through their respective data paths.

Reproducible PCK parameter snapshots and element propagation, scenario binding to external kernels and hashes, and removal of remaining paths that bypass the shared state service remain open. Non-Earth access is still unavailable. Solar illumination, verified kernels for other systems, localization of dynamic trajectory notices, Web and cross-platform acceptance also remain open.

## 0.1.43 progress and remaining work

Element orbits can bind the selected host's GM in an external text PCK, with its file hash and exact value. Each calculation or report uses one verified snapshot. Read blocks of managed SPKs are checked for integrity; a hash identifies content but does not establish publisher identity. Project schema 9 stores GM bindings and rejects older schemas without modifying the original file.

Manual SPKs require an expected hash; meta-kernels load metadata only, and non-SPK binary files and DAF summary chains are bounded. Each session also limits kernel count and estimated resource weight. Manual SPK loading is unavailable in the UI; CLI queries run in a separate session. Element orbits remain a two-body approximation using TAI time differences; consistency with the selected GM source's time scale and resulting errors need independent verification. Next, preserve kernel identity through projects, reports and all query paths, and complete UI manual loading and element-orbit exports. Non-Earth access, solar illumination accuracy, localization of dynamic trajectory notices, Web and other platform acceptance remain open.

## Next dynamics time-scale acceptance gate

The dynamical time scale of the elements and the scale convention of GM must be declared separately; neither can be inferred from the PCK format or its hash. Unknown, incompatible or unsupported conventions must not produce a calculation. For an explicitly TDB model, convert both TAI epochs before taking their difference; a TT interval is equal to the TAI interval. Velocities with respect to TAI seconds, host SPK velocities and orbit-period sampling must use a consistent time basis. Changing the time parameter alone is not a full BCRS/GCRS coordinate transformation. Check conventions against [NAIF's time documentation](https://naif.jpl.nasa.gov/pub/naif/toolkit_docs/C/req/time.html) and [conic interface](https://naif.jpl.nasa.gov/pub/naif/toolkit_docs/C/cspice/conics_c.html).

Use a circular orbit, independent NAIF time formula and known GM as a reference, and separately test approximate time conversion, the velocity chain rule, period sampling and error rejection. Such a test establishes only the specified vector and tolerance, not accuracy across all epochs. Document the current single-sine TDB approximation and its limitations. At the user's request, the new schema rejects old schemas without a legacy compatibility fallback; a failed read must not overwrite the original file.

## 0.1.45 progress

The native GUI and control channel verify manually selected SPKs outside the engine lock and commit through the shared command; a changed kernel set rejects stale results. The GUI shows the request's path, digest and source caveat, including that the path may change. Each control service bounds concurrent verification. Web background manual loading, the dynamics time-scale gate above, element exports, solar illumination and non-Earth access remain open.

## Open scene coordinate-scale boundary

`WorldSnapshot` does not yet carry coordinate scale. Solar-system and other views can still place SPK bodies together with geocentric TLEs, facilities and other mission objects. Equal numerical origins do not establish scale compatibility; the precision of these combinations is unverified. The next step is for the state service to expose origin, orientation, time and coordinate scale, with rendering, 2D views, reports and screenshots enforcing the same contract. Combine them only after a transformation is implemented and independently verified; otherwise report unavailable. Geocentric mission views and celestial views should each remain usable, without presenting hiding as a precise conversion. Natural-satellite tracks also need the hash of each sample's actual kernel rather than paths alone.

## 0.1.46 progress

Project schema 10 requires separate explicit dynamics conventions for orbital elements and GM; old schemas are not automatically migrated. Geocentric TT elements can be used with a matching GM binding. TDB elements and SPK mission objects whose general states lack coordinate-scale identity are unavailable for state and export. Native ET SPK queries identify the TDB velocity basis and actual kernel hashes for states or individual samples. When such velocities enter a TAI state, the existing single-term approximation is used; its physical accuracy and date range have not been measured.

This stage does not claim to resolve the scene-scale mixing above, per-sample hashes in natural-satellite view trajectories, full GCRS/BCRS conversion, solar illumination or other open work.

## 0.1.47 progress

The engine and renderer no longer re-anchor analytic children or non-Earth analytic surface objects onto SPK parents. A missing demonstrably compatible chain reports unavailable. 2D and 3D share structured reasons, prioritized and localized in eight languages; PNG export is rejected before writing when it cannot reliably represent the notice. Analytic-only and complete-kernel paths remain separately available.

This stage does not implement the coordinate-scale contract above or validate solar illumination and per-sample provenance for natural-satellite view tracks. The known scene-scale mixing, snapshot integrity and non-Earth mission capabilities remain open under the acceptance gates above.
