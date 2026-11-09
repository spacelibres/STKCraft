# ADR 0008: Unified celestial hierarchy and 3D pipeline

Date: 2026-11-09. Status: accepted.

## Context

The original architecture called for a wgpu scene graph. The earlier implementation composed independently projected software images and screen primitives. Planet ownership also differed between the catalog and BodyId. Fixing radii or individual visibility checks could not establish shared spatial semantics.

## Decision

- ephem::universe owns the navigation hierarchy: Milky Way -> Solar System -> Sun -> planets/dwarf planets -> natural satellites. It contains 164 physical catalog entries and two structural nodes. Missing ephemerides remain unavailable.
- Mission states retain f64 ICRF km/km/s and TAI. Existing host fields and project schemas remain compatible. Navigation does not change the mission central body. The existing 32 supported BodyId entries remain the available mission hosts; catalog navigation does not imply precise propagation support.
- Scenario elapsed time resolves to absolute TAI before conversion to the shared TLE epoch. UTC ordinal dates use time/chrono, including historical leap offsets, valid year lengths and fractional seconds.
- Surface sites follow their host attitude; sensors inherit their parent's host and state. Kernel center overrides rebase local mission offsets and unresolved descendant centers.
- WorldSnapshot, Camera3d, PreparedFrame and GpuRenderer serve both the window and native offscreen output. Finite geometry shares perspective projection, a floating origin, reverse depth and ray/ellipsoid picking.
- Earth uses WGS84. Texture UVs, graticules and sites share geographical parameters; graticule samples follow mesh edges to avoid incompatible curvature approximations.
- The galactic structure is distant LOD in the same local solar-system chart. Near-Earth calculations never acquire a light-year translation. The user-provided local `assets/user/milky_way.png` is a world-space overview texture, not a galactic dynamics model or stellar ephemeris; near views use a directional sky environment.
- The galactic overview omits the directional sky and clears to black outside the image. Its Solar System marker reuses the Sun color. Other galaxies and Milky Way nebulae appear as grouped names without invented positions, trajectories or picking targets. The window and PNG output share these references.
- UI handles presentation and navigation. Globe, SolarSystem and Galaxy are focus presets with analysis panels retained. Geographic maps keep their separate cartographic projection. Legacy software scene APIs remain for existing callers and historical regressions; application 3D paths and CLI/control PNG export use the unified pipeline.

## Data and dependencies

Galactic overview scale follows the order of magnitude in [ESA's Guide to our galaxy](https://www.esa.int/Science_Exploration/Space_Science/Gaia/Guide_to_our_galaxy). The solar galactocentric distance uses 8178 pc from [GRAVITY 2019, A&A 625 L10](https://doi.org/10.1051/0004-6361/201935656). No external artwork or article text is copied; the image is illustrative, not a source of measured positions.

wgpu 30 matches eframe 0.37; pollster 0.4 is native-only for offscreen waiting. MIT/Apache-2.0 options are selected, including permissive options of multiply licensed transitive dependencies. Optional features with only non-allowlisted licensing are not enabled. No new imagery or fonts are added.

Browser builds exclude the native TCP HTTP provider and native file dialogs, returning explicit unavailable states. AI remains disabled by default. GPU failures return errors independently of mission persistence and analysis.

## Verification

Regression coverage includes hierarchy uniqueness/cycles, hosted state transforms, absolute-time invariance, UTC ordinal/leap boundaries, body-fixed camera projection, WGS84, kernel center rebasing, occlusion, visible-crescent picking, reverse depth and PNG readback. The GPU smoke requires an explicit native adapter run. These checks do not establish STK numerical parity or cross-platform performance.
