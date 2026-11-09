# Orbit data integrity and rendering implementation plan

> Execute in small verified milestones, including regression tests, versioned changelog and a runnable versioned executable.

**Goal:** Remove invented physical states and make displayed trajectories traceable to real scientific sources, with smooth bounded rendering.

**Architecture:** Catalog identity is separate from ephemeris availability. A state or track requires a sourced analytic model within its validity interval or actual kernel samples; absent data stays unavailable. The camera must not draw parent-scale paths as local satellite tracks, and trajectory tessellation must be bounded and based on projected curvature without interpolating across missing data.

**Constraints:** No fabricated phases, inclinations, satellite locations or surface maps; no compatibility fallback; official references and explicit model/data coverage; shared ICRF/TAI state; external licensed assets; retain user-owned data; respect GPU limits and WASM; `cargo xtask ci` before commit.

1. [x] Reproduce the Saturn-view long polyline and remove the parent-scale trajectory from local views; ensure sampled paths do not bridge missing segments.
2. [x] Replace fixed 180-segment planetary rendering with bounded screen-space adaptive tessellation, testing near-plane and zoom cases against independent geometry.
3. [x] Remove invented circular satellite/dwarf-planet ephemerides and their phase/inclination constants. A satellite without an appropriate SPK must be unavailable, never positioned by a synthetic fallback.
4. [ ] Audit analytic planet/Sun/Moon models against NASA/JPL sources and validity ranges, and make quality and uncertainty visible; kernel trajectories must be sampled from their actual loaded kernel.
5. [ ] Remove synthetic planetary/satellite surface images and unsourced fake real-object sample elements; use only verified sources or explicit unavailable states. Preserve synthetic inputs only in clearly isolated tests.
6. [ ] Audit all remaining catalog radii, gravitational parameters, galaxy representations and display approximations, recording source and uncertainty; eliminate or disable physical assertions that cannot be supported.
7. [ ] Check documented spacecraft illumination, PBR artistic defaults and ring texture mapping against the no-fabricated-data requirement; separate display assumptions from measured physical data.
8. [ ] Validate real SPK playback and rendering at several epochs, complete all project gates and rebuild a versioned local executable.

Primary references: JPL approximate planetary states https://ssd.jpl.nasa.gov/planets/approx_pos.html ; NASA/JPL satellite ephemerides https://ssd.jpl.nasa.gov/sats/ephem/ ; NAIF SPK documentation https://naif.jpl.nasa.gov/pub/naif/toolkit_docs/C/req/spk.html .
