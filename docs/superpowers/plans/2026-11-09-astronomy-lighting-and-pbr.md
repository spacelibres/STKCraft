# Astronomy accuracy, solar geometry and PBR implementation plan

> Execute incrementally with the executing-plans skill, independent regression tests and a versioned changelog for every verified milestone.

**Goal:** Make time, celestial constants and solar illumination traceable to authoritative data, then use that same geometry in a physically motivated GPU presentation.

**Architecture:** Keep physical states, time scales and data provenance below rendering; calculate illumination from positions in one declared frame and epoch. Rendering consumes that geometry but does not define mission-analysis accuracy. Build visual materials on the existing wgpu/WGSL pipeline with externally stored, licensed textures.

**Global constraints:** TAI internal time; ICRF km and seconds; frame transforms through `frames`; explicit data coverage, source and uncertainty; no fabricated precision or fallback directions; bounded resource loading; no embedded image assets; support native and WASM; `cargo xtask ci` before commits.

## Work items

- [ ] Audit TAI/UTC/TT/TDB, leap-second boundaries, IERS UT1 and polar-motion inputs; compare to primary published references and disclose validity/accuracy. Fix discrepancies with independent boundary vectors.
- [ ] Audit all catalog body radii, gravitational parameters, shapes, rotation models and parent relationships against individually cited JPL/IAU sources; distinguish equatorial, polar and mean radii. Record missing values and uncertainty rather than inventing them.
- [ ] Build a reusable geometric Sun direction/incidence API using a common epoch and frame, reject invalid/coincident inputs, and test with independent analytical cases. Clearly distinguish geometric and apparent directions, source quality and unmeasured ephemeris error.
- [ ] Remove renderer fallback light directions and verify illuminated and dark hemispheres against geometric Sun vectors; unknown geometry must not look like measured sunlight.
- [ ] Audit spacecraft illumination, occultation and HPOP SRP: separate analysis from rendering, document currently cylindrical shadow and approximate ephemeris, and implement tested finite-Sun penumbra and panel-facing geometry before claiming planning accuracy.
- [ ] Create a PBR material contract and WGSL shader using physically meaningful lighting and color spaces, with bounded external maps and a documented fallback. Verify native and WASM and inspect screenshots.
- [ ] Source a redistributable Saturn-ring texture with exact provenance and permitted licence, map it to the existing physical ring plane, and test UV/radius, occlusion and view changes; avoid claiming unmeasured photometry.
- [ ] Validate against independent JPL/NAIF test cases at multiple epochs, bodies and positions, document residuals and remaining gaps, then update the versioned changelog and local executable.

## Primary references

- JPL planetary constants: https://ssd.jpl.nasa.gov/planets/phys_par.html
- BIPM 28th CGPM resolution 5: https://www.bipm.org/en/cgpm-2026/resolution-5
- IERS time arguments and Earth orientation data: https://www.iers.org/IERS/EN/Service/FAQs/thenewiauresolutions/TimeargumentforusingIERSproducts/TimeargumentforusingIERSproducts.html
- NAIF illumination geometry: https://naif.jpl.nasa.gov/pub/naif/toolkit_docs/C/cspice/ilumin_c.html
