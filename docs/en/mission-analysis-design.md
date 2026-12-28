> 2026-12-22 · 0.1.116 · Baseline 117ca79 · Partial implementation and proposed work · English draft pending review · [中文](../mission-analysis-design.md)

# STKCraft mission analysis design and acceptance criteria

**Three questions drive the design.** When can a station or sensor observe the spacecraft? Which windows become invalid after an edit? Can another engineer reproduce a deliverable from the project, sources and settings? The UI, reports and automation must agree on these answers before constellation analysis and planning reuse them. Follow P1 through P4 of the [project plan](project-plan.md).

## 1. Reference workflows

| Action | Public STK behavior | STKCraft acceptance criteria |
|---|---|---|
| Set the mission interval | [Scenario time](https://help.agi.com/stk/content/stk/sc-01.htm) distinguishes the epoch from the analysis interval | Use signed TAI offsets. Import, reopen, playback reset and default analysis use the scenario start. Explicit zero still selects the epoch |
| Select a site, satellite or sensor | [Constraints](https://help.agi.com/stk/Content/stk/ConfigConstraints.htm) apply to both objects | Require both site masks and sensor apertures where applicable. Additional elevation and pointing conditions remain directional from the first endpoint |
| Compute and inspect | [Access reports and graphs](https://help.agi.com/stk/Content/training/L1_AccessReports.htm) relate intervals to graphics and the timeline | Compute per station, align, select and seek across tracks. The table, graphics and linked reports follow the selected result. Flag missing boundary evidence. See [track verification](superpowers/plans/2026-12-21-mission-foundations.md#p2b-track-verification) |
| Edit and export | [Access updates](https://help.agi.com/stk/13.1.0/Content/stk/AccessBehaviors.htm) include recalculation and report refresh | Prompt for recomputation and block stale exports now. Future background results may refresh automatically only after a revision check |
| Plan and assess coverage | [Mission sequences](https://help.agi.com/stk/Content/training/Astro_AutoSequence.htm) and [coverage metrics](https://help.agi.com/stk/13.1.0/Content/cov/fom.htm) | Define state, intervals, quality and missing data before adding segments and point metrics. Acceptance is pending |

These references establish behavior only. Numerical agreement with STK 13.1.0, relative performance and overall completeness remain **unverified**. No STK comparison run took place. Historical [gaps](gaps.md) provide tracking IDs.

## 2. Findings, corrections and evidence

| Prior behavior and impact | Implementation | Reproducible counterexample |
|---|---|---|
| Default analysis started at zero and playback stretched short scenarios to a minute | [Scenario::analysis_minutes](../../crates/scenario/src/lib.rs), [playback](../../crates/ui-egui/src/lib.rs), [load and import](../../crates/engine/src/commands/scenario.rs), [CLI](../../apps/stkcraft-cli/src/main.rs) | Native file covering 30 to 90 seconds after epoch, .sc with distinct start and epoch 60 seconds apart, 18 seconds of playback across epoch, omitted CLI start versus explicit zero |
| Reversing a pair lost the site mask. A sensor could ignore its own aperture | [access::evaluate](../../crates/access/src/lib.rs) | An eastbound straight line at 7 km/s starts 500 km above an equatorial site at closest approach. Half-duration is 500/7 seconds for a 45° mask and 500·tan(15°)/7 seconds for a zenith cone with 15° half-angle. Both directions agree within 0.01 seconds. A north-facing sensor sees no pass |
| Geocentric closest approach missed grazing occultations. A rectangular tracker lost an on-axis target at zenith | los_clear and rect_fov_ok in the same file | Offset the WGS84 meridian tangent at parametric latitude 45° by about 10 m each way. Reverse endpoints and preserve each verdict. Both angles vanish on axis |
| The panel forced 60 s / 1 s, reports recomputed with other settings and edits could relabel old windows | [Request](../../crates/engine/src/commands/access.rs), [panel](../../crates/ui-egui/src/panels/access.rs), [delivery](../../crates/ui-egui/src/panels/report.rs) | Compare every interval at 37 s / 0.01 s and match preview to saved CSV. Reject old windows after changing constraints, endpoints or sampling, or recreating a same-name scene through the engine |
| Rounding to 0.001 minutes merged distinct endpoints. Empty results looked like failures | [Reports](../../crates/report/src/lib.rs), [charts](../../crates/engine/src/commands/report.rs) | A 0.00001 minute interval retains both endpoints. An empty table has headers. An empty chart cannot overwrite a file. Reject reversed, overlapping, nonpositive or overflowing durations |
| A gap between LSK and SPK loading looked idle. Verification changes could leave cached results valid | [Queue](../../crates/ui-egui/src/managed_kernels.rs), [revision](../../crates/engine/src/lib.rs), [OEM](../../crates/engine/src/commands/oem.rs) | Hold startup requests while work remains queued. Withdrawing GM or restoring OEM availability changes the revision. Moving the playhead alone preserves windows |

Run `cargo test --workspace mission_pair` for the main cases. Additional tests live in `gm_snapshot_policy_tests`, `oem_import_tests` and `managed_kernels::tests`. Inputs use synthetic geometry and the project's demo.

## 3. Data flow and lifecycle

1. **Scenario.** Schema 14 stores objects with scenario-local IDs, source bindings, epoch, analysis interval, step and tolerance. Subtract integer nanoseconds before converting to minutes. Use existing frame and unit interfaces for site coordinates, angles and distances. The camera has no role in the calculation.
2. **Request.** access.compute takes startMinutes / stopMinutes. Reports and charts take fromMinutes / toMinutes. Missing bounds use the same scenario interval. Commands can override sampling and tolerance in seconds. The panel uses the scenario settings. A request accepts up to 64 extra constraints.
3. **Solver.** Evaluate both endpoints in Earth ECEF using one mission snapshot. Check interval endpoints before sampling and bisection. Allow one million evaluations including both bounds and refinement, depth 64 per grid cell and 10,000 windows. Errors discard partial results. Explicit los uses WGS84. Without it there is no automatic intersatellite occultation. Terrain, light time and aberration are absent. Short events can fall between samples. Tolerance applies only to detected boundaries.
4. **UI.** AccessRun holds the SceneRevision, ordered pair, active constraints, windows and total duration. Changes to scene identity, revision, kernels, EOP, published GM or OEM availability invalidate old results. Hiding an endpoint hides the line. Edits require recomputation. Successful empty calculations can produce a report. Missing sources or solver failures cannot.
5. **Delivery.** Reports default to current access. Clear the checkbox for a separate pair. Preview, files and charts reuse the windows and check freshness before writing. The limit is 10,000 rows. Externally supplied windows undergo structural, ordering and numerical checks. Their origin cannot be verified. CSV/TXT still lack the full configuration for independent reproduction.

## 4. Architecture and staged acceptance

| Priority and scope | Observed boundary | Decision and test for acceptance |
|---|---|---|
| P1a Objects and references · F1/F4/FF1 | Schema 14 binds sensor parent and tracking edges by ID. Commands accept names and expose IDs. Only satellites, facilities, targets and sensors participate | Reject duplicate IDs, cycles, dangling links and incompatible versions. Verify rename, retarget, deletion, undo branches and reopening. See the [identity tests](superpowers/plans/2026-12-21-mission-foundations.md). Native sidebar selection and visibility still use names |
| P1b State and propagation · F2/F3/N2/N3 | OrbitSource distinguishes TLE, elements, SPK and OEM with different frames, time scales and coverage | Key state queries by object, host, epoch, axes, origin, model, source digest and EOP. Compare public vectors at each epoch. Name the failing time for missing data. Never interpolate across a gap or silently change models |
| P1b Access · F5/N4/F17–19 | Earth geometry with adaptive or fixed discovery, final brackets and all failed conditions on the invisible side. Off-axis rectangular roll remains undefined when boresight and reference coincide | [Independent comparisons](superpowers/plans/2026-12-21-mission-foundations.md) and analytic tests cover short pulses, tangency, direction changes, midnight and sampled dependency failures. Address other extrema and coverage holes, then define roll before extending polygons and terrain |
| P1b/P3 Exchange · FF5/FF21/FF27 | [Exchange policy](scientific-data-exchange.md) distinguishes project files, scientific messages and read-only kernels | List supported message subsets, units, frames and losses in each direction per CCSDS 502.0-B-3, 505.0-B-3 and 301.0-B-4. Test unsupported valid data, malformed data and missing data separately. Exclude .sc write-back |
| P2 Background work · H/P/S | [P2a](superpowers/plans/2026-12-21-mission-foundations.md#p2a-measurements) runs one access, report or chart job outside the lock, with cancellation, revision and export checks for native panels and control. No queue. Measured local submission, execution, cancellation, second-client response and process working set | Follow the [runtime design](runtime-and-data-services.md) to measure first frames and end-to-end cancellation. Ordinary CLI and WASM remain synchronous. Cross-process recovery, job idempotency and process isolation are pending |
| P2 Workspace · F6/U1/U3/U4/U8/L | Track comparisons, [named views and replay](superpowers/plans/2026-12-21-mission-foundations.md#p2c-replay-verification) and [linked object selection](superpowers/plans/2026-12-21-mission-foundations.md#p2d-selection-verification) are available. Ambiguous matches require an explicit track choice. [Shared playback marks](superpowers/plans/2026-12-21-mission-foundations.md#p2i-range-and-playback-verification) support snapping, seeking and looping without changing the analysis interval. [Event navigation](superpowers/plans/2026-12-21-mission-foundations.md#p2j-navigation-verification) seeks boundaries on the current track or visible sources with separate stepping and bidirectional playback. [Solo](superpowers/plans/2026-12-21-mission-foundations.md#p2m-solo-verification) temporarily isolates the selected source. Show all restores every source while preserving analysis inputs and reports. | Synchronize selection across tree, properties, 2D, 3D and timeline. Show pair, interval, units, sources, readiness and failure causes. Exercise select, jump and export in Chinese and English with both themes, keyboard, scaling and no GPU |
| P2 Deliverables · F7/U6 | The timeline, named view replay and gap CSV share a [numeric interval table](superpowers/plans/2026-12-21-mission-foundations.md#p2e-interval-verification). [Local AER](superpowers/plans/2026-12-21-mission-foundations.md#p2f-aer-verification) shares samples across rows, tracks and plots. [Orbit state](superpowers/plans/2026-12-21-mission-foundations.md#p2g-orbit-report-verification) shares explicit or default samples across lanes, tables and plots. [Access reports](superpowers/plans/2026-12-21-mission-foundations.md#p2h-access-report-verification) plot the full span and its gaps. Linked exports recompute and check all endpoints. External lists alone cannot establish provenance | Use one numerical table with units for reports, plots and batch work. Attach snapshot, algorithm version, settings, quality and hashes. Inventories provide text tables only. The legacy Rust chart API only knows the window envelope. Use the numeric table for full-span plots. Compare values, plotted points and reimported data. Never compute from display rounding |
| P2 Automation and knowledge · E1/KN/SK/SL/AI | [MCP](mcp.md) exposes 23 tools, 16 in read-only mode, with a [mission skill](../../.agents/skills/stkcraft/SKILL.md). Saved tracks, interval reports, site CSV and engine errors checked across interfaces. [Schemas](../../crates/engine/src/params.rs) cover top-level keys | [Read-only mounts](standards-library.md), PDF pages and [scoped requests](ai.md) verified locally, including refusals without consent or keys. Command-shaped replies remain text. External providers and remote bridges remain unverified |
| P3 Mission planning · F9/F10 | One propagation cannot represent mission events and maneuvers | Compose initial state, propagation, stopping event, impulse, further propagation and constraint evaluation. Compare coasting with the baseline. Check position continuity, velocity change and fuel limits across an impulse. Save and replay segment by segment |
| P4 Extended analysis · F8/F11–16 | A single pair cannot establish area coverage, schedules or link quality | Match one point and one satellite to access before adding unions, multiplicity, maximum gaps and path intersections. Distinguish missing data from zero coverage. Give communications, radar, imaging, orbit determination and conjunction analysis separate models, validity domains and independent cases |

When tracks share both endpoints, `L1` through `L8` identify pinned lanes by their saved color slot. `L0` denotes an unpinned result. The number follows the pin across reordering and can be reused after removal. Regular rows show the explicit minimum elevation in degrees if the entire number fits. Hover for all filters on narrow and compact rows.

### Boresight and rectangular field of view

See STK [orientation conventions](https://help.agi.com/stk/Content/stk/sn-orientation.htm) and [rectangular patterns](https://help.agi.com/stk/Content/stk/sn-01.htm). The local horizon model does not assume vehicle attitude or a discipline-specific axis mapping. For azimuth A measured north through east and elevation E above the horizon, ENU components are boresight f = (sin A cos E, cos A cos E, sin E), width w = (cos A, −sin A, 0) and height h = w × f. Earth up follows the WGS84 geodetic normal. For tracking, normalize f × up for w. A norm at or below 64 machine epsilons for binary64 indicates numerical degeneracy.

Compare the two projected angles along w and h relative to f, including boundaries. A finite forward rectangle requires both half-angles below 90°. Wider legacy settings retain independent projected angular limits. The 3D view then draws only the boresight with a notice. Drawn length illustrates direction only. Hiding a target or mount also hides the sensor in the view and image export. Pointing calculations still use the full scenario. The timeline preserves lane colors, outlines active clips and labels full solved durations when space permits.

### Spacecraft sensor states

A center-mounted sensor on an OEM spacecraft has its own `objectId`. The mount supplies `positionSourceId`, position, velocity, owner and interpolation evidence. `object.state` and orbit reports query location independently of pointing. Continuous operations check the mount's usable segments. Access also checks the tracked object. A grid of valid nodes cannot bridge an unsupported interval.

Use the [STK center location](https://help.agi.com/stk/content/stk/snLocation.htm) and [tracking direction](https://help.agi.com/stk/Content/stk/referenceFramesSensorPointing.htm) as behavioral references. Selecting a spacecraft sensor in the timeline keeps that sensor as the ICRF report target. Details and independent tests are in the [execution record](superpowers/plans/2026-12-21-mission-foundations.md#p2u-verification).

### Ground observer AER rates

The interface follows the ground observer directions and three rate fields in [STK AER Data](https://help.agi.com/stk/subsystems/dataproviders/Content/html/dataProviders/AER_Data.htm). Choose a site-to-satellite track and select AER rates. Three timeline lanes show the rates of azimuth, elevation and range. Selecting a point or table row seeks to its original time. Switching sites, recomputing or changing cadence expires the previous preview.

- Formula `access.aer.localRates` differentiates [ESA Navipedia ENU equations 6–11](https://gssc.esa.int/navipedia/index.php/Transformations_between_ECEF_and_ENU_coordinates). Subtract observer position and velocity from the target in ECEF. Project both differences into the stationary geodetic ENU basis. Rates use degrees and kilometres per TAI second. Recession is positive. Geometric calculations omit refraction, light time and aberration.
- When horizontal distance divided by range is at most 16 binary64 machine epsilons, both angular rates are undefined. Range rate remains available. Curves break at missing values and between windows. The default 60-second display interval can miss short peaks. Derivatives come from simultaneous states independently of plot spacing.
- Rust callers use `Table::rate_rows()` and `chart_series` on the result of `stkcraft_report::aer::sample`. The [read-only MCP preview](mcp.md#ground-observer-aer-rates), report export and charts share the same solver and grid. See [P2q verification](superpowers/plans/2026-12-21-mission-foundations.md#p2q-verification).

### Per-pass elevation and slant range

[STK AERSummary](https://help.agi.com/stk/SubSystems/dataProviders/Content/htmlStyles/Access/Reports/AERSummary.htm) defines the field scope. Select a ground station source track and open AER summary. Four lanes show the extremum events. Click a marker or report event row to seek to its original TAI time. Recompute after changing the track, settings or inputs. In Rust, call `stkcraft_report::aer::summarize` with the request, windows and resolver from the same solution. See [MCP](mcp.md#aer-pass-summaries) for automation.

- Split each window into equal panels, bounded by both the search step and the requested interval. Time means are integrals divided by actual duration. Compare the [Simpson](https://dlmf.nist.gov/3.5.ii) mean for one panel with that for two half panels. Subdivide up to 24 levels when either difference exceeds 1e-7° or 1e-6 km. These are refinement criteria only.
- Compare endpoints, quarter points, midpoints and bisection probes at detected rate reversals. Refine brackets to the smaller of one millisecond and the access time tolerance in at most 64 steps. Keep zero-rate and vertical samples. Ties use the earliest time. Multiple reversals between probes may escape detection. Retain boundary estimates even slightly below the horizon.
- A request supports up to 10,000 windows and 1,000,000 paired state evaluations. Unresolvable TAI nanoseconds, missing states or failure to converge within budget fail the request. Default 60 s geometry and rates are unchanged. Methods and thresholds are local choices. [P2r verification](superpowers/plans/2026-12-21-mission-foundations.md#p2r-verification) checks numerical consistency only.

### Daily Earth orientation and the timeline

In Tools → SPICE Kernels → IERS · finals2000A, enter a local path and the expected SHA-256 from an independently trusted copy. Review the prediction option. The digest authenticates bytes against that expectation. It cannot establish who published them. The same native commands work in CLI scripts and the control channel.

- `eop.load` accepts `path` and `sha256`. The first selection defaults to `allowPredicted=false`. Changing a pinned digest or prediction policy requires `replace=true`. An ordinary rebind retains the saved policy. Review the dates in `scenario.info.eop.coverage` after binding. They describe the populated knots, including predictions. No automatic download or out-of-range extrapolation.
- `eop.at` accepts a UTC string in `epoch` or TAI `minutes` from the scenario epoch. Omitting both samples the cursor. The response distinguishes UT1−UTC in seconds, polar motion in arcseconds and both prediction flags. The daily model interpolates UT1−TAI and polar motion linearly with elapsed TAI. No LOD, subdaily tides or celestial pole offsets. Transforms retain the existing truncated nutation and velocity models. States using centered differences require coverage at both half-second neighbours.
- The read-only reference lane shares zoom and time with the access tracks. I denotes Bulletin A entries with I flags. P means one or both inputs draw on a prediction. A blocked interval is ineligible. Exact knots use only their own flags. The reference lane stays visible during solo. The file digest appears in `stateContext.dailyEop.sha256`. The separate `eopSha256` also binds interpolation policy and availability. Unverified caller-supplied windows do not inherit these claims.
- [IERS Conventions chapter 5, equation 5.1](https://iers-conventions.obspm.fr/content/chapter5/icc5.pdf) separates celestial orientation, Earth rotation and polar motion. This model omits celestial pole offsets. Celestial-only rotations and Earth-fixed site pairs are independent of the daily table. States crossing the Earth-fixed boundary depend on it under a daily policy. Include sensor tracking targets when checking dependencies. [STK Earth orientation settings](https://help.agi.com/stk/content/stk/sc-earthdata.htm) inform the workflow comparison only. Missing required data fails the calculation without zero substitution or extrapolation.
- `stateContext.dailyEop` separates file binding (`loaded`) from dependency (`used`). Unused tables carry no prediction flags. When used, `supportStartTai` and `supportStopTai` extend the closed interval by 0.5 s at both ends. Check polar motion and UT1 separately. Interval products conservatively include daily knots between samples. CSV and TXT comments express these bounds in TAI seconds since 2000-01-01T00:00:00 UTC. The reference lane and `eop.at` show point quality. Velocity may need an adjacent prediction. Recompute context digests for daily policies after upgrading.
- Schema 14 gains optional `finals2000a` containing only the digest and policy. Rebind the same bytes before computing states that require the table. Earlier readers reject the optional extension. To deliberately switch to a constant, give all three values to `eop.set`. Preserve the original project separately.

See [P2n evidence](superpowers/plans/2026-12-21-mission-foundations.md#p2n-validation) for external inputs and comparison limits.

### Displayed instant and source

[STK scenario Earth orientation](https://help.agi.com/stk/content/stk/sc-earthdata.htm) exposes source selection, loading and coverage. STKCraft requires explicit rebinding and digest validation of pinned tables and rejects extrapolation. Rust `Scenario::orientation_at` supplies the values, TAI instant and quality flags from a single evaluation. `OrientationAt::record` produces the [comparison fields](mcp.md#check-a-scene-image). Map, orbit and globe views show the daily epoch and I/P status. Accuracy remains `unverified`.

Scene PNGs carry that record. Window captures and standalone report charts are separate interfaces. Interactive views can show partial results with warnings. Scene export requires a current state for each requested object, excluding explicitly hidden objects. Gaps at other times, clipping, occultation and curve refinement limits remain separate issues. See [P2s verification](superpowers/plans/2026-12-21-mission-foundations.md#p2s-verification).

## 5. Reproduction and comparison protocol

Run these JSON lines in one engine session. Keep inputs, algorithm version and individual windows with each result.

```jsonl
{"method":"scenario.demo"}
{"method":"access.compute","params":{"from":"Goldstone","to":"ISS (ZARYA)","constraints":[{"type":"minElevation","minElevationDeg":10}]}}
{"method":"report.generate","params":{"kind":"access","from":"Goldstone","to":"ISS (ZARYA)","constraints":[{"type":"minElevation","minElevationDeg":10}],"format":"csv"}}
```

In the 0.1.116 demo the step is 30 s, the tolerance is 0.5 s and EOP is zero_default. All 28 intervals and durations matched the CSV exactly, totaling 146.5390625 minutes. This checks internal consistency only.

Expand Step in the access panel, edit the values and click Apply sampling. This issues one undoable `access.settings` change. Recompute to use the revised result in reports. To reproduce the fixed-grid baseline below, add `"searchMode":"fixed","stepSeconds":300,"toleranceSeconds":0.05` to params in the second command above and vary the step. Hold all other inputs fixed and match intervals by positive overlap.

| Step (s) | Windows | Total (min) | Missing against 5 s | Largest matched boundary difference (s) |
|---:|---:|---:|---:|---:|
| 300 | 26 | 139.879761 | 2 | 0.0354 |
| 120 | 28 | 146.541504 | 0 | 0.0244 |
| 60 | 28 | 146.541504 | 0 | 0.0244 |
| 30 | 28 | 146.541504 | 0 | 0.0244 |
| 10 | 28 | 146.544922 | 0 | 0.0000 |
| 5 | 28 | 146.544922 | 0 | 0.0000 |

**Step and tolerance control different errors.** The 300 s step missed two windows despite small differences at matched boundaries. Reduce step to check detection before adjusting tolerance to check boundaries. The 5 s run is an internal reference using the same solver and may itself miss events.

**Adaptive discovery.** With `searchMode` omitted or set to `adaptive`, [access-v2](../../crates/access/src/search.rs) bisects grid cells to at most 60 s. This is an engineering limit on probe spacing. If the visibility at both ends is equal, a sign change of the range-squared derivative or a change of failed conditions (including opposite sides of a range band) prompts further probes down to the requested tolerance. A transition brackets an edge. Refine by bisection and report its midpoint. Two shoulder probes distinguish a lone hit from sustained visibility when possible. An isolated hit does not establish a positive duration. Both modes retain observed gaps even when shorter than the tolerance.

Peak elevation and minimum range occur at different times in general. For a fixed Earth site or its sensor at either end, transform the relative velocity into the same ENU basis as the sightline. Use `access.aer.localRates` to detect strict sign changes of elevation rate when visibility agrees. Subdivide under the same work and time limits. A vertical singularity supplies no angular derivative. A moving local vertical needs a separate basis derivative. Adaptive `access-v2` keeps `elevationSubdivisions` as the subset of `subdivisions` triggered solely by a reversal of elevation rate at a fixed ground endpoint. Recompute adaptive v1 results before using `expectedContextSha256`. The fixed grid keeps `access-v1`.

Following the [STK AER sampling convention](https://help.agi.com/stk/Content/stk/tools-01.htm), each pass has at least three samples. Geometry and rate samples keep both edges. If there is no interior grid point, the solver inserts the TAI midpoint or fails when it cannot distinguish all three instants. Check `stateContext.aer.minimumSamplesPerWindow` (3). The midpoint need not be a peak.

**Historical access-v1 run.** At 300 s and 0.05 s the adaptive run found 28 windows. Its maximum discovery gap was 37.5 s. It took 19,779 evaluations compared with 2,693 in fixed mode. The [independent comparison](superpowers/plans/2026-12-21-mission-foundations.md) measured a maximum boundary difference of 0.018114 s on this run. A narrower pulse, multiple changes in one bracket or a data hole between probes can still escape detection. Use a smaller step and check convergence for the actual constraints.

Fix epoch, time scales, TLE, Earth model, EOP, masks, light-time settings, sampling and tolerance on both sides. Record counts, missing and extra intervals, start and end offsets, total duration difference and reasons for exclusions. Match by overlap and inspect splits and merges before comparing timestamps. Public references cannot establish numerical agreement. Follow the [comparison protocol](target-app-parity.md). Keep only synthetic inputs and permitted measurement summaries in the repository.

Totals include the [near-Earth SGP4 drag correction](superpowers/plans/2026-12-21-mission-foundations.md). Recompute windows from earlier builds before comparing boundaries.

## Revision history

| Date | Change | Summary |
|---|---|---|
| 2026-12-22 | minor | Identify sensor axes and rectangular aperture semantics |
| 2026-12-22 | minor | Cover OEM sensor mounts, trajectory provenance and MCP permissions |
| 2026-12-22 | minor | Describe adaptive elevation turns and the three-point minimum per AER pass |
| 2026-12-22 | minor | Check the displayed Earth orientation across project rendering, PNG and MCP |
| 2026-12-22 | minor | Per-pass AER extrema, time means and event times |
| 2026-12-22 | minor | Add geometric ground observer AER rates, signs, units and singular cases |
| 2026-12-22 | minor | Explain daily table dependency, velocity support and digest refresh |
| 2026-12-22 | minor | Document daily Earth orientation, reference lane and rebind policy |
| 2026-12-22 | minor | Record temporary access track solo and visibility restoration |
| 2026-12-21 | major | Document mission analysis, project identity, counterexamples, event discovery staged acceptance, local analysis, multitrack timeline, named view replay, object selection and multitrack gap verification, plus read-only project replay across interfaces, citation checks and AI consent |
