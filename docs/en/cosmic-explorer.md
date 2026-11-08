# Universe explorer

English draft — awaiting human review. This is feature documentation, not release notes.

The default view provides a searchable hierarchy, breadcrumbs, and an inspector with host relationships, data status and primary sources. Click to inspect, double-click to explore, drag to orbit, right-drag to pan, and scroll to zoom. Close-up frames the selected planet; Reset camera restores the system scale.

Scopes include the Milky Way, Solar System, all eight planetary systems and catalogued natural satellites, representative exoplanet systems, spacecraft, mission satellites, comets and the Kuiper belt. The stellar catalog is representative: TRAPPIST-1, Proxima Centauri, 51 Pegasi and HR 8799. TRAPPIST-1 has seven selectable planets and HR 8799 has four. This is not a complete stellar or exoplanet survey.

## Time and mission state

An open scenario supplies its clock. An empty workspace previews from the stated 2026-01-01 UTC epoch; playback and the seven-day scrubber update positions without creating a scenario or changing its central body. Artificial satellites come from the open scenario or an explicitly loaded sample. Existing TLE propagation is Earth-centered; satellites in Sun/Moon scenarios are reported unavailable rather than moved to an incorrect origin.

## Data limits

| Content | Source and limits |
|---|---|
| Solar bodies and moons | Existing body catalog; analytic models, circular approximations and SPK states remain distinct. Missing moon orbits remain in the hierarchy without invented spatial markers. |
| SPK | TAI is converted to TDB/J2000 ET. Precise relative states require a matching precise parent origin, except the defined geocentric zero. |
| Spacecraft | Voyager 1/2 and New Horizons use JPL Horizons geometric heliocentric ICRF samples or supplied SPK states. |
| Comets | Halley, 67P and Encke use the same conventions. Tails are illustrative symbols. |
| Sample coverage | Daily states from January 1 through January 8, 2026 at 00:00 TDB. Linear interpolation accuracy is `unverified`; no extrapolation. Exact queries are retained with the data. |
| Exoplanets | Host relationships and orbital scales have sources. Phases, orientations, galactic layouts and display colors are illustrative, not predicted ephemerides. Unspecified radii remain unspecified. |
| Kuiper belt | Bounded procedural annulus around 30–50 AU. Particles are not named measured objects. |

Distances within a system use linear km scaling; visibility markers are enlarged. Layout and textures do not establish measured accuracy. The running application does not automatically download catalogs or ephemerides.

## Launch and export

```sh
cargo run -p stkcraft -- --explore milky-way
cargo run -p stkcraft -- --explore jupiter --zoom 100
cargo run -p stkcraft -- --explore trappist-1-system
cargo run -p stkcraft -- --explore spacecraft
cargo run -p stkcraft -- --sample --explore artificial-satellites
cargo run -p stkcraft -- --explore kuiper-belt --screenshot kuiper-preview.png
```

`--explore` applies to the native window and software PNG export. The UI command palette exposes `view.explore.<catalog id>` routes. These routes change display focus without editing scenario objects.

Primary references: [Horizons API](https://ssd-api.jpl.nasa.gov/doc/horizons.html), [NAIF SPK](https://naif.jpl.nasa.gov/pub/naif/toolkit_docs/C/req/spk.html), [NASA exoplanets](https://science.nasa.gov/exoplanets/exoplanet-catalog/), [JPL satellite elements](https://ssd.jpl.nasa.gov/sats/elem/), [satellite physical parameters](https://ssd.jpl.nasa.gov/sats/phys_par/), [Kuiper belt](https://science.nasa.gov/solar-system/kuiper-belt/). Individual objects retain their specific source links.
