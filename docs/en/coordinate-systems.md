# Coordinate systems

Status: F2 core, renderer/UI migration is a later task. This document is the source of truth for
the body hierarchy, global origins and body-fixed frames implemented in `crates/ephem/src/bodies.rs` and `crates/ephem/src/origin.rs`.

## Conventions

- Internal positions are ICRF, kilometres; velocities are km/s.
- Internal time is an exact `stkcraft_time::Epoch`: integer TAI nanoseconds since the 2000-01-01T00:00:00 UTC instant.
- Body identity is the NAIF integer id: `BodySpec::body_id`, `BodyId::catalog_body`, `BodyId::from_naif_id`
  and `BodyCatalog::by_naif_id` link the 164-row catalogue and the 32 typed bodies by NAIF id, never by
  display name. `BodyId::parent` is the one parent table used for owner chains; a test asserts it agrees
  with the catalogue `parent` for every typed body.
- `ObjectState.identity` binds each sample to the scenario instance, external source generation, object, position source, owner, origin, exact TAI epoch, physical inputs and EOP. `resolve_for_body` also checks the requested frame and finiteness. Installing a kernel or changing OEM availability invalidates prior samples. These checks detect substitutions and stale data. A custom resolver is still responsible for the numbers it supplies.
- `body` and `parentBody` identify the dynamical owner. `centralBody` is only the display centre. A fixed state on Mars is relative to Mars even in an Earth-centred view.
- For geocentric TLE states, SGP4, two-body and HPOP supply TEME velocity. `frames::transform_state` computes Rv + (dR/dt)r. Only R is differenced at the two TAI instants 0.5 s on either side, holding r fixed. The same rule applies to an OEM state rotated from ICRF, including at its coverage endpoints. J2 and J4 retain a one-second position difference to include the moving orbit plane and changing angular rates. See [scope of the numerical checks](superpowers/plans/2026-12-21-mission-foundations.md).
- The display central body can be any of the 32 typed bodies (`scenario::CentralBody` maps one to one onto `BodyId`;
  project files store the catalogue id, such as `titan`); `body.set` and `scenario.set centralBody` refuse other names
  and leave the scenario unchanged. It only decides the view and never changes the owner of a mission state.
- `object.state` refuses SPK satellites and their sensors in every frame with the mission state service's reason,
  like every other entry, and accepts only `origin` `geocentric` for every object. Raw kernel states come from
  `kernel.state` (`target`, `center`, `et` in TDB seconds; TDB-rate velocity; `coordinateConvention: unverified`).
  This holds until coordinate-scale-aware SPK mission states are implemented.
- The display central body types convert through `BodyId`, not strings: `scenario::CentralBody` (Earth, Sun,
  Moon) has `body_id()` and the parser `CentralBody::parse`; the 32-variant `render::CentralBody` has the total
  mappings `typed_body()`, `from_body_id()` and `from_scenario()`.
  `render::CentralBody` keeps no string tables of its own: display names come from `BodyId::name()`, lowercase
  ids from the body catalogue by NAIF id, and `from_id` resolves exact (case-sensitive) catalogue ids, accepting
  only the 32 typed bodies; the typed mapping to `BodyId` is the only hand-written table left.
- Only the 32 typed bodies can be dynamical owners. `scenario::parse_owner_body` reports a catalogue body outside
  them (such as Phoebe) as unsupported, distinct from an unknown name: project files fail with
  `ScenarioError::UnsupportedOwner`, and command parameters fail with "<key>: <id> is in the catalogue but is not
  supported as a dynamical owner".
- Creating a satellite, facility or target (`object.create.satellite`/`facility`/`target`) requires an explicit owner
  (`body` or `parentBody`); there is no Earth default, matching project files, which require `body`. A missing owner
  fails with "body: explicit dynamical owner required" and leaves the scenario and undo history unchanged. The DEBUG
  trace `engine::object_body_param` records only which keys were present and the owner NAIF id or refusal class,
  never the input text.
- Scene orbit periods and GM sources have one origin: the verified mission snapshot
  (`MissionSnapshot::orbit_periods`/`orbit_gm_bindings`). Without a snapshot the GM-independent rule
  `Engine::interactive_orbit_periods`, the same as `interactive_mission_state`, gives TLE periods only; element and SPK
  satellites are excluded by orbit-source kind and there are no GM sources. The view, the export and the headless
  screenshot all go through `orbit_scene_inputs`/`universe_scene_options`.
- A successful control-channel `ui.screenshot` reply carries `analyticBodies`: the catalog ids of analytic bodies the GUI
  export labels (`WorldSnapshot::analytic_body_ids`). Trajectories are sampled with the engine lock released, so
  `ensure_screenshot_inputs_unchanged` compares the epoch, kernel generation and scene revision before and after and
  refuses on any change.
- Headless images (the control-channel `ui.screenshot`, the app's `--screenshot` and the CLI `render`) share one set of
  checks once the world is built, `automation::check_headless_world`: it records the first scene notice with the
  engine, refuses a scene with a notice, then refuses an undrawn element satellite; its DEBUG trace records object,
  path and notice counts and the class (`ok`/`refused_notice`/`refused_elements`), never names or text. All of them draw
  at a time set through `time.set` (`automation::set_headless_minutes`): the CLI `render --minutes M` (default 0) and
  the app's `--minutes` refuse NaN and infinity and allow negative values before the scenario epoch; both print
  `wrote <path> (minutes: M, eopSource: …)`, plus `analyticBodies` when analytic bodies are drawn. The CLI `render`
  DEBUG trace is `cli::render`.
- The 2D map applies the 3D analytic-label rule to its terminator Sun: when the scene inputs hold kernel bodies but not
  the Sun (and the Sun is not kernel-described without a chain), the Sun comes from the analytic ephemeris, so the map
  labels it "analytic ephemeris (accuracy unverified)" on screen and in PNG exports and `Scene::analytic_bodies` lists
  `sun`; without kernel bodies nothing is labelled. A failed Sun direction transform keeps its error text. The DEBUG
  trace `render::map_sun` records the Sun source class, whether the terminator was drawn and the EOP class (provided or
  zero default).
- Without EOP, Earth-rotation results (Earth-fixed frames, ground objects in any frame, element satellites in geocentric
  frames) use a zero EOP. State, subpoint, access and report replies name the policy in `eopSource`
  (`provided`/`zero_default`). The class has one rule, `Scenario::eop_source` (DEBUG trace `scenario::eop_source`);
  `engine::eop_source`, the world snapshot and scenes (`WorldSnapshot::eop_source`, `Scene::eop_source`) take it from
  there. The zero default is visible on every surface: the status lines of the 3D, 2D orbit and 2D map views, and PNG
  exports (drawn on the map and 2D orbit images, written to the status bar for 3D), show one line "EOP: zero default …
  set with eop.set" (`ui::eop_scene_label`) after the hidden-body lines and before the analytic-ephemeris label; the
  galaxy view shows none. The `ui.screenshot` reply carries `eopSource`, the app's `--screenshot` and the CLI `render`
  print `eopSource: …` in their output line; `report.generate` writes the zero-EOP line under the TXT title and as a leading `# ` comment
  line in CSV, `report.chart` in its title; the `propagate.track` reply carries `eopSource`. None of it appears once
  EOP is set.
- Body selection and camera focus in the UI are view state: `StkApp::central_body` is read from the engine but
  never written back. A UI test checks that selecting any of the 32 bodies, focusing, switching to solar-system or
  galaxy views and resetting the camera leave the saved project bytes, owners, units, undo history, engine clock
  and published object states unchanged.
- A host body that no loaded SPK describes uses the analytic ephemeris, labelled `analytic` with unverified
  accuracy. A host body that a loaded SPK does describe (as segment target, or as the centre of a natural body)
  never falls back to the analytic ephemeris: an epoch with no SPK chain to Earth is an error naming the NAIF id,
  the ET and the ET span of the loaded segments.
- Scene bodies follow the same rule as hosts. A body that a loaded SPK describes (as segment target, or as the centre
  of a natural body) but that has no chain to Earth at the current ET is listed in `scene_states().kernel_unavailable`;
  the scene hides it with the structured notice `KernelStateUnavailable` instead of drawing an analytic state, and so
  do its descendants up to Earth. The PNG export and the automation screenshot refuse such a scene. A body that no SPK
  describes is still drawn from the analytic ephemeris beside kernel bodies, labelled "Analytic ephemeris, accuracy
  unverified", and does not block export; Earth, the exact geocentric origin, is never labelled. The all-analytic
  scene without kernels keeps its existing note. The DEBUG trace `render::scene_bodies` records per-source counts and
  catalog ids.
- A body trajectory's sampling window is sized from the epoch state, so a body without a state at the epoch is not
  sampled; the engine gives its class in `unavailable`: `uncovered_at_epoch` (a loaded SPK describes it but gives no
  state about the host at the epoch) or `not_kernel_described`. The view notes every `uncovered_at_epoch` body on its
  own, and a trajectory whose body or host is not in the scene is noted "SPK trajectory not drawn" instead of being
  dropped silently (DEBUG trace `render::add_body_trajectories`: drawn trajectories, missing bodies or hosts, notes).
- Earth-owned element satellites with a verified GM answer in every geocentric frame (`ecef`, `itrf`, `j2000`,
  `gcrf`, `mod`, `tod`, `teme`) by the scenario convention: the position is the same ICRF mission state rotated with
  `frames::transform`, and the velocity is a 1 s TAI central difference in the target frame. The `ecef` result equals
  the `bodyfixed` one, so access can use element satellites. Element satellites owned by other bodies stay ICRF-only;
  `ned`/`enu` need an observer and stay refused. The DEBUG trace `engine::element_frame_state` records the frame,
  minutes, time scale and owner NAIF id.
- Access solving checks its state dependencies first: both endpoints are evaluated at the window start and stop
  through the same path sampling uses, before any interior sample or refinement. A state that cannot be
  resolved at a bound fails as `AccessError::Dependency` naming the bound; configuration errors such as a
  non-Earth host or a missing tracking target keep their own error.
  A state that fails inside the window, after both bounds passed, fails as `AccessError::InteriorDependency`:
  "access dependency unavailable inside the interval at M min: ...", still error class `dependency`, with no windows
  (DEBUG trace `access::interior_dependency`; the compute trace carries `failed_at_minutes`). Objects with a non-Earth
  host are refused before any host or chain lookup, so a chain-limited host cannot reach access solving today.
  Orbit reports follow the same rule: the target is resolved at the first and last report time before any interior
  sample (`report::preflight`); a bound failure gives "report dependency unavailable at the {start|stop} bound (M min):
  ...", a later failure "... inside the interval at M min: ...", with error class `dependency` and no partial report
  (the DEBUG trace `report::generate_with_resolver` carries `failed_at_minutes`).
- `SceneRevision` carries data content identity: the kernel-set identity is a SHA-256 over each loaded kernel's
  kind, origin and content SHA-256 (binary PCK/CK included) in priority order, without paths; the EOP identity is a
  SHA-256 over the canonical bit patterns of the three values (-0.0 as 0.0) plus source and version, and is empty
  without EOP. Both are computed on demand, so equal data gives equal digests in any engine or edit history.
- Natural-satellite owner chains have independent numerical tests: Moon (through the Earth-Moon barycentre) and Titan
  (through the Saturn barycentre and the SSB) hosts, and the SPK spacecraft they own, are compared at every numeric
  entry point (`resolved_host_state`, `mission_host_position`, scene body positions, and `kernel.state` about Earth, the
  owner and the SSB) with synthetic SPK edges summed by hand and rotated with a hand-written frame bias. A broken chain
  is an error, never an analytic fallback; `object.state` refuses these spacecraft. Keplerian elements owned by a moon and surface objects on a
  kernel-described host remain explicitly refused.
- Body-fixed `object.state` results come from the mission state service (`MissionSnapshot`). Facilities, targets and
  sensors on them are converted once from their stored latitude, longitude and height (WGS84 for Earth, the reference
  ellipsoid elsewhere), with zero velocity, independently of how the host's inertial state is sourced; bodies with no
  rotation model (such as Titan and Phobos) are refused. Earth satellites and their sensors use the ITRF state with scenario EOP, subject to the same model and GM checks. For moving objects elsewhere, subtract the host, rotate with the IAU model and difference positions over one TAI second. SPK
  satellites and sensors on them are refused with the same reason as in ICRF.
- `object.subpoint` converts a satellite's body-fixed mission state to WGS84 geodetic coordinates (the same GM
  snapshot and refusals) and is offered only for Earth-owned satellites; facilities and targets return their stored
  latitude, longitude and height. Results name the owner body (`body`) and the datum (`datum`: WGS84 for Earth, the
  reference ellipsoid elsewhere). Sensors and SPK satellites remain refused.
- The orbit report (`report.generate kind=orbit`) fills its `parent_state_source` column on the report's own sample
  grid (`orbit_sample_minutes`, 11 times) and asks the mission snapshot's `orbit_host_source` for the host-state
  source; if the rows and the grid differ in length the command fails instead of shifting the column.
- Each session has one GM snapshot source (`engine::gm_snapshot`). Headless sessions (CLI, MCP, the headless
  screenshot) verify the bound PCKs synchronously for each operation. The GUI app verifies them once in the background
  and publishes the result to the engine: the canvas, sidebar, PNG export, access and report panels and an in-process
  control channel all use only that result. While it is not published or no longer matches the scenario, element
  satellites are refused with "pending background PCK verification"; TLE satellites are unaffected, and the UI thread
  never reads PCK files. `scenario.info` reports binding status from the same source.
- The headless and control-channel screenshots share one check (`automation::ensure_screenshot_elements_drawn`): an
  element satellite with no object or no orbit track in the world snapshot refuses the screenshot instead of silently
  vanishing from it. The reason is the satellite's own world note (starting with "name: "), or a generic one. Sensors
  follow their parent satellite, so a missing parent already refuses.
- A multi-edge SPK chain (for example Titan -> Saturn barycentre -> solar-system barycentre -> Earth-Moon barycentre ->
  Earth) is usable only where every edge covers the time: outside any edge's coverage the host resolver, the scene,
  body trajectories and `kernel.state` for SPK spacecraft refuse or leave a gap, never using the analytic ephemeris and never drawing
  a line across the boundary. When the body's own segments cover the time but another edge of the chain does not, the
  error says so, distinct from the body's own segments ending (`engine::chain_gap_class`); a time between two of the
  body's own segments is classed `inside_own_gap` and the error names a gap in its own data ("a gap between its own
  segments"), not another edge. Where several segments of one target cover a time, NAIF priority applies (the last
  loaded wins): when a higher-priority segment does not cover the time another route is used automatically; when it
  covers the time but a later edge of its route does not, no other route is retried and there is no chain at that time
  (`SpkSet` selects one segment per target at each time).
- The hosts body trajectories are sampled about have one rule (`render::trajectory_hosts`), called by every GUI
  view, the PNG export, the app's headless screenshot, the control-channel screenshot and the CLI `render`: the
  solar-system view (or the focus `solar-system`) takes the Sun; the 2D orbit view takes the focus body; a globe
  takes the focus body and its catalog parent (Earth and the Sun for Earth, Titan and Saturn for Titan); the map and
  galaxy views take none. The control-channel screenshot and the CLI `render` have an Earth-globe default camera, so
  they take Earth and the Sun. The focus is trimmed and lowercased; a focus outside the catalog is kept as given,
  without a parent, and the trajectory query reports it.
- Scene inputs (kernel body positions, bodies a loaded SPK describes but cannot place, ET, body trajectories, orbit
  periods and GM sources) have one source: `Engine::scene_inputs` builds a `SceneInputs` from one `scene_states()` call
  and `Engine::scene_orbit_inputs` (the mission snapshot's periods and GM sources, or TLE periods only and no GM sources
  without one), and `SceneOptions::from_inputs` turns it into render options. The CLI `render`, the headless screenshot
  and the control-channel screenshot all go through this pair; the GUI 3D/Orbit2d views, 2D map and PNG export use the
  same cached view inputs (`view_scene_inputs`), and the export refreshes that cache for the current epoch first, so it
  writes the inputs the view shows. `SceneOptions` has one default (label avoidance on).
- The GUI 3D/Orbit2d views, 2D map and PNG export all draw from one visible scenario (`ui::visible_scenario`): objects
  hidden in the sidebar, with the sensors on or aimed at them, are not drawn and do not take part in the export's
  refusal checks (a hidden unverified element satellite or SPK satellite no longer blocks the export; shown again, it
  refuses as before). When an access line's endpoint is hidden, a 3D export leaves the line out and says so in the
  status line instead of failing.
- The GUI scene PNG export (Orbit2d, 3D and map views) uses the same background-verified GM mission snapshot as the
  interactive view. Element satellites are exported only when that snapshot matches the current scenario and every
  element satellite, and every sensor on one, resolves from it. With no snapshot, a stale one or an unresolvable
  satellite the export is refused and nothing is written, so no object silently disappears from the image. Orbit
  periods and GM sources come from the same snapshot.
- A `BodyState` is always reported in the selected global `Origin` and carries the
  root-to-body `parent_chain`, including the body itself.
- Angles are radians in code; catalogue constants below are written in degrees because their
  public sources are in degrees.

## Modules

The core lives in `stkcraft_ephem::bodies` (hierarchy, BodyState, BodyFrame, FramePath)
and `stkcraft_ephem::origin` (Origin and `body_state`). Root re-exports are
`stkcraft_ephem::{BodyId, BodyState, BodyFrame, FramePath, BodyError, Origin, GlobalOrigin,
body_state}`.

## Body hierarchy

`BodyId` is a solar-system hierarchy rooted at the Sun:

- Sun
- Mercury, Venus, Earth (Moon), Mars (Phobos, Deimos)
- Jupiter (Io, Europa, Ganymede, Callisto)
- Saturn (Mimas, Enceladus, Tethys, Dione, Rhea, Titan, Hyperion, Iapetus)
- Uranus (Miranda, Ariel, Umbriel, Titania, Oberon)
- Neptune (Triton)
- Pluto (Charon)

`BodyId::parent()`, `BodyId::chain()`, `radius_km()`, `mu_km3_s2()` and `naif_id()` are the
catalogue API. Minor satellites outside this list must be added with a real ephemeris/attitude
source before they can produce a `BodyState`.

## Global origins

`Origin` (alias `GlobalOrigin`) has three values:

| Origin | Status | Definition |
|---|---|---|
| `Geocentric` | Supported | Earth centre; analytic geocentric ephemeris |
| `Heliocentric` | Supported | Sun centre; geocentric vector minus geocentric Sun vector |
| `Ssb` | **Unsupported** | Solar-system barycentre; no barycentre ephemeris is loaded |

`Ssb` returns `BodiesError::Unsupported("solar-system barycentre (SSB) is not implemented")`.
It is never approximated by the Sun or Earth origin. The same rule applies to any body without
analytic ephemeris: `BodyId::Titan`, for example, returns `Unavailable`, not a fabricated state.

## BodyState

```text
BodyState {
  body, origin,
  position_icrf_km, velocity_icrf_km_s,
  attitude_icrf_to_body (unit quaternion),
  angular_velocity_body_rad_s (body-fixed),
  parent_chain
}
```

Velocity is a one-second central difference of the selected-origin ephemeris position. Attitude
is the ICRF-to-body-fixed rotation; angular velocity is the body spin vector in body-fixed axes.

## Body frames and ENU

`BodyFrame` is an orientation frame, not a translation:

- `Icrf`: identity.
- `BodyFixed { body }`: ICRF to body-fixed.
- `Enu { body, lat_deg, lon_deg }`: ICRF to east/north/up at a body-fixed site.

For Earth the body-fixed rotation is the GMST approximation used by `frames::icrf_to_ecef`
(`Rz(-GMST)`). For other supported bodies the IAU pole model is

```text
body_from_icrf = [ R3(W) R1(90deg - dec) R3(90deg + ra) ]^T
W(t) = W0 + Wdot * (t / 86400 s)
```

with constant J2000 pole/RA values and linear W. Supported bodies are the Sun, Moon, Mercury,
Venus, Mars, Jupiter, Saturn, Uranus, Neptune and Pluto. Earth's special GMST path is documented
above. Other satellites return `Unsupported` for attitude rather than inventing a pole.

`FramePath` is an orientation path: an `Origin` plus zero or more `BodyFrame` entries. The last
entry is the active transform; the earlier entries record the root-to-body provenance
(`FramePath::for_body` builds the full chain). `transform_from_icrf`/`transform_to_icrf` apply the
terminal frame. Point translation is separate and comes from `BodyState` or the selected origin.

## API summary

```rust
BodyId::Earth.state(Origin::Geocentric, time)?; // BodyState
BodyFrame::body_fixed(BodyId::Mars).transform_from_icrf(v, time)?;
BodyFrame::enu(BodyId::Earth, lat_deg, lon_deg).rotation_from_icrf(time)?;
FramePath::new(Origin::Heliocentric).with_frame(BodyFrame::body_fixed(BodyId::Moon));
```

## Precision and limitations

- **SSB is not implemented.** No barycentre ephemeris is bundled. Callers must handle
  `Unsupported` explicitly.
- **Minor satellites have no state.** Only Moon is in the analytic ephemeris; other satellites
  are catalogue entries and intentionally return `Unavailable`.
- **IAU poles are constant J2000 values with linear W.** Pole precession/period terms, nutation
  and polar motion are not applied. Earth uses GMST, not full ITRF (no EOP/polar motion).
- **Attitude is not SPK/CK.** A later task must provide kernel-backed attitude when available;
  this core does not pretend that approximate IAU rotation is a CK attitude.
- **No frame translation.** `BodyFrame` rotates orientation only. Use `BodyState` positions for
  origin translation; there is no automatic body-centre translation in `FramePath`.
- The analytic body ephemeris uses a 1 s central position difference. Object velocity conventions depend on the model above.

## J2000 and ICRF frame bias

The mean equator/equinox of J2000.0 and the ICRS/ICRF are not identical. The frames crate applies
the IAU 2006 frame bias from ERFA bi00/bp00:

```text
B(GCRS -> J2000) = Rx(-deps) Ry(dpsi*sin(eps0)) Rz(dra)
dpsi = -0.041775 arcsec, deps = -0.0068192 arcsec, dra = -0.0146 arcsec, eps0 = 84381.448 arcsec
J2000 -> ICRF = B^T
```

`frame_bias_icrf_to_j2000()` and `frame_bias_j2000_to_icrf()` are public. MOD/TOD and the
Earth-fixed chain include the bias before precession/nutation. The matrix is orthogonal to
double precision; it carries no precession, nutation or EOP model of its own.

**Rotation convention.** The IERS/ERFA matrices R1, R2 and R3 rotate the coordinate frame (passive), while
`Mat3::rot_x/rot_y/rot_z` rotate the vector (active): R_i(a) = rot_i(-a). The frames crate writes every published
formula through `frame_rot_x/y/z`, which negate the angle. Before 0.1.73 the bias, precession, nutation and
polar-motion matrices used the active helpers directly, so each was applied in the inverse direction: ICRF and
MOD/TOD/ITRF differed by about twice the precession angle (about 0.67 degrees in 2026). The bias now matches the
published IERS rb matrix within 1e-14, bias with precession matches the ERFA pmat06 test matrix within 5e-8,
nutation matches its closed form, and polar motion places the CIP at (xp, -yp, 1) in the ITRS.

**SPK input axes.** Following the [NAIF frame convention](https://naif.jpl.nasa.gov/pub/naif/toolkit_docs/C/req/frames.html#ICRF%20vs%20J2000), frame 1 data in DE440s, SAT441, JUP365 and MAR099 are already aligned with ICRF. The reader applies this rule only when the verified SHA-256 matches the [catalog](../../assets/naif/kernels.tsv). Renaming a file cannot select the axes. See the [DE440 check](superpowers/plans/2026-12-21-mission-foundations.md).

Other SPKs and raw `Spk::parse` or `Spk::from_path` inputs retain the mean J2000 assumption. Confirm this with the supplier before using those results. Rust callers with known ICRF input can use `Spk::from_path_with_frame1_axes(path, Frame::Icrf)` for an unverified file. This does not authenticate the file. Engine commands still require a verified SPK. Explicit J2000 and EME2000 conversions are unchanged.

## SPK types 9 and 13

`ephem::spice` reads these two unequal-step state segments in the layout of the NAIF SPK Required Reading. A segment holds, in order:

1. N six-component states (km, km/s);
2. N epochs (TDB seconds past J2000);
3. a directory of every 100th epoch, floor((N - 1) / 100) entries;
4. the degree (type 9) or the window size minus one (type 13);
5. N.

The segment must hold exactly 7N + floor((N - 1) / 100) + 2 words, and the epochs must be finite and strictly increasing; otherwise it is refused (`Malformed`). A request outside the first and last epochs is `OutOfRange` and is never extrapolated.

Both types use control word + 1 consecutive states, chosen by `mathlib::num::centred_window`:

- with an even count, the request lies between the two middle states;
- with an odd count, the window is centred on the nearest state, taking the earlier one on a tie;
- near either end of the segment, the window keeps its size and includes the first or last state.

- **Type 9** interpolates all six components with Lagrange polynomials (`num.interp.lagrange`), so velocity comes from the stored velocities.
- **Type 13** fits each position component and its velocity with a Hermite polynomial (`num.interp.hermite`) and takes the velocity as the derivative of that polynomial.

This reader accepts at most 64 type 9 points and a type 13 window of at most 32. These are STKCraft's hostile-input bounds, not NAIF limits.

Before 0.1.104 the reader used an invented layout (the first three words read as mid/radius/n, then 7-word records), so real type 9/13 kernels were refused or misread; files written in that old layout are now refused. The interpolation is checked only against closed-form polynomials and independent calculations, not against an owner-run CSPICE comparison, so its accuracy is `unverified`.

## CCSDS OEM evaluation

`formats::oem::oem_ephemeris` checks whether a parsed OEM (CCSDS ODM 502.0-B-3) can be computed with and places it on the internal TAI timeline in ICRF km and km/s. `OemEphemeris::state_at` interpolates only inside coverage.

**Time**

- The whole message must use one TIME_SYSTEM (UTC, TAI, TT, GPS or TDB).
- Every epoch is converted through `formats::timecode`.
- Other time systems are refused by class.

**Object and center**

- All segments must describe the same object: OBJECT_NAME and OBJECT_ID must both match.
- CENTER_NAME must name a body of the `stkcraft-ephem` hierarchy (case-insensitive). Barycenters and other names are refused.
- States are relative to that center.

**Frames**

- ICRF and GCRF are used as ICRF axes.
- EME2000 and J2000 positions and velocities are rotated by the constant `stkcraft-frames` frame bias.
- Frames that need velocity transport, such as TEME, TOD, MOD and ITRF, are refused for now (`unsupported_frame`).

**Interpolation and time domain**

Process each segment independently following [CCSDS 502.0-B-3 §5](https://ccsds.org/Pubs/502x0b3e1.pdf). Epochs strictly increase within START_TIME and STOP_TIME. The usable bounds default to the first and last samples and must lie within the sample span. Adjacent usable spans may share one endpoint, where the later segment wins. Support points outside the usable span may contribute within the same segment. Never extrapolate or combine segments.

| Declaration or explicit choice | Degree d | Evaluation |
|---|---|---|
| Neither supplied | None | Exact TAI samples only. The usable span must contain a node |
| LINEAR | 1 | Two rows, linear interpolation of all six components |
| LAGRANGE | 1 to 63 | d + 1 rows, six independent polynomials |
| HERMITE | Odd, 3 to 63 | (d + 1) / 2 rows, position and slope constraints. Differentiate for velocity |

- Match integer TAI epochs first and return the transformed node directly. For interior epochs use the SPK 9/13 centering rule, favoring the left node in a tie. Convert only the selected nodes to floating-point seconds relative to the query.
- Missing methods yield `missing_interpolation`, invalid usable spans yield `bad_useable`, requests outside the bounds yield `outside_coverage` and holes yield `coverage_gap`. A partial method and degree pair is invalid.
- Screen for numerical instability using the absolute sum of Lagrange basis weights, or the sum of their squares for Hermite. Return `ill_conditioned` if this estimate times node count times binary64 epsilon exceeds the square root of epsilon, or the sum of the weights departs from unity by more than that threshold. Recompute Hermite with negated time, reversed samples and negated slopes. Restore the derivative sign and refuse component discrepancies above 1e−7 km or 1e−9 km/s. These checks cannot bound physical orbit errors.
- Body-fixed velocity for non-Earth OEM owners uses the supplied velocity relative to the host. Compute Rv + (dR/dt)r by differencing only rotations at ±0.5 TAI seconds with r fixed. This avoids requesting states outside the coverage.

**Exchange and drawing**

`formats::ccsds` exposes `parse_oem`, `write_oem`, `parse_oem_xml` and `write_oem_xml`. Supported inputs are KVN and an unqualified XML subset with one OEM, alone or within an NDM, versions 2.0 and 3.0. XML structure and units follow [505.0-B-3](https://ccsds.org/Pubs/505x0b3e2.pdf). Runtime parsing uses no network or XSD validator. The model keeps supported fields and optional three-axis accelerations (km/s²), unused in interpolation. Rewriting drops comments, original envelope choice, layout and numeric spelling. Evaluation refuses covariance, reference frame epochs and unmodeled extensions. Retain original bytes separately.

Ground tracks and 3D paths sample the intersection of scenario and coverage, at most 2,001 points, normally at least 10 s apart. In 3D subtract the host at the sample time and add its current position. A new segment, failed query or missing model breaks the line even if the display grid misses the gap. A singleton can locate an object. A center-mounted sensor on an OEM spacecraft has its own `objectId`. The mount supplies `positionSourceId`, position, velocity, owner and interpolation evidence. `object.state` and orbit reports query location independently of pointing. Continuous operations check the mount's usable segments. Access also checks the tracked object. A grid of valid nodes cannot bridge an unsupported interval.

Fixed azimuth and elevation on an Earth satellite use the local ENU axes of the WGS84 ellipsoid in both access and 3D. Nadir at −90° follows the ellipsoid normal. The spherical radial direction can differ. Tracking uses the simultaneous line of sight. Offset mounts and spacecraft body attitude are unsupported.

[Validation methods and results](superpowers/plans/2026-12-21-mission-foundations.md) include public NASA ISS products and separate ERFA and SciPy calculations. Physical orbit accuracy and agreement with STK remain `unverified`.
