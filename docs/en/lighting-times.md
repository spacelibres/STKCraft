# Earth satellite lighting times

2026-12-30 · P2fa · [中文](../lighting-times.md)

[STK Lighting Times](https://help.agi.com/stkdevkit/Subsystems/dataProviders/Content/htmlStyles/Satellite/Reports/Lighting_Times.htm) is the interface reference for the three phase groups. The report lists intervals in time order and indexes them by sunlight, penumbra and umbra. Matched STK measurements remain unavailable.

## Filter access by lighting

For a night station viewing an illuminated satellite, choose umbra at the source and sunlight at the destination in the desktop access panel. Enable line of sight. A dash leaves that endpoint unrestricted. Pin the track and save the view for recomputation on desktop and web. Hover a track for its endpoint conditions and solar source. The separate lighting overlay follows playback without changing access constraints.

These `access.compute` arguments assume a facility named Site and a satellite named Satellite.

```json
{
  "from": "Site",
  "to": "Satellite",
  "constraints": [
    "los",
    {"type": "lighting", "endpoint": "from", "condition": "umbra"},
    {"type": "lighting", "endpoint": "to", "condition": "directSun"}
  ]
}
```

The [STK lighting enumeration](https://help.agi.com/stkdevkit/Content/DocX/STKObjects~Enumerations~AgECnstrLighting_EN.html) defines six choices. For a single phase use `directSun`, `penumbra` or `umbra`. For either phase in a pair use `penumbraOrDirectSun`, `penumbraOrUmbra` or `umbraOrDirectSun`. Every entry in the constraint list must hold. Sensors use their mount. A saved track records `filters.lighting` with at least one of `from` and `to` and one shared `sunSource`. The default is `de440s`. Low precision `analyticPreview` requires an explicit choice. Older readers may reject projects containing this field.

At a surface site, measure solar centre elevation h against the local geodetic horizon. Both h and apparent solar radius a are in radians. Sunlight requires h ≥ a and umbra requires h ≤ −a. All other cases are penumbra. This excludes terrain, refraction and horizon dip at altitude. The site's elevation mask for the target still applies independently. See the spacecraft model below. Both endpoints share a TAI instant and use the scenario Earth orientation to transform the Sun from ICRF to ECEF. `Stkcraft.lighting_access` covers real inequalities only.

Inspect `stateContext.access.geometry.lighting` for the model and kernels. Each probe classifies each constrained endpoint once, counted in `lightingTests`. Both fixed and adaptive searches subdivide direct jumps between full sunlight and umbra. Access uses its own step and can miss entire short events between probes. Check constraint indices and crossing brackets and repeat with a shorter step.

## Play intervals in the 3D view

Select an Earth satellite and use the sun icon on the desktop timeline or the web 3D toolbar. The default requires verified DE440s and naif0012.tls. The warning icon explicitly requests a low precision preview marked ≈. The web view works without a saved access timeline. Closing the lighting layer preserves the current instant and existing access and chain results.

All three lanes share one playhead. Hover for details. Selecting a clip seeks halfway between the upper bound of entry and the lower bound of exit. Highlighting uses estimated boundaries, including entry and excluding exit. A minimum display width keeps short penumbras visible. Read TAI durations and contact bounds from the report. Globe shading is illustrative. Satellite phase comes from the report.

Recompute after changes to the project, Earth orientation or kernels. Both clients use `LightingPlayback::checked` to match the object, epoch, time range, sources, intervals and digest. The digest checks consistency. The session establishes project authorization.

## Query and export

Call read-only `report.preview` on a loaded project. The example assumes an Earth satellite named Vanguard with orbit and solar ephemeris coverage for the first twelve hours from the scenario epoch.

```json
{"kind":"lighting","target":"Vanguard","fromMinutes":0,"toMinutes":720,"stepSeconds":60,"toleranceSeconds":0.001,"format":"csv"}
```

- Rust callers can use `Engine::mission_snapshot().lighting_times`. Omitted endpoints use the analysis period. Offsets are TAI minutes from the scenario epoch. The maximum span is seven days. Step and tolerance default to the scenario access settings.
- The default `sunSource` is `de440s`. The host must bind de440s.bsp and the active naif0012.tls against the [SHA-256 pins](../../crates/modules/src/propagation/lunisolar.rs). Missing files, mismatched digests and unavailable orbit or solar positions return errors. Low precision estimates require explicit `analyticPreview`.
- Read `intervals` using zero-based indices such as `sections.sunlight.indices`. Each interval and group has a decimal string `durationNs`. Boundaries display UTC and durations use continuous TAI. Endpoints clipped to the analysis period carry `clipped` and a blank radius in CSV.
- Keep the model, input digests, step, tolerance and result digest in `stateContext.lighting`. For local export with write permission, send the same parameters to `report.generate` with `path` and `expectedContextSha256` set from the preview's `stateContext.lighting.contextSha256`. A changed result prevents overwrite. TXT and CSV provenance lines start with `#`.

## Model and limits

The disk geometry follows Montenbruck and Gill, *Satellite Orbits*, chapter 3 and is shared with the radiation pressure calculation. See [STK solar radiation pressure](https://help.agi.com/stkdevkit/Content/hpop/hpopSRP.htm). Satellite and Sun positions use simultaneous geocentric ICRF axes. The spherical Earth uses the WGS84 equatorial radius of 6378.137 km and the nominal solar radius is 695700 km per IAU 2015 B3. The model omits atmosphere, oblateness, lunar occultation and light time.

Let a and b be angular radii of the Sun and Earth seen from the satellite, and c their angular separation in radians. With Earth in front, c ≥ a + b gives sunlight and b ≥ a + c gives umbra. Remaining cases including annular overlap are penumbra. Earth behind the Sun gives sunlight. The Lean lemma `Stkcraft.earth_lighting` covers only the real angular inequalities. Ephemerides, floating point, search and physical accuracy require independent validation.

Discovery steps are capped at 60 seconds. Different endpoint states trigger bisection on TAI nanoseconds, including a search for penumbra between sunlight and umbra in either direction. Inseparable boundaries and budgets above one million evaluations or ten thousand intervals return errors. Boundary and duration bounds are conditional on the detected crossings. Equal endpoint states can hide brief grazing events. Reduce the step to check stability. Tolerance limits the width of detected brackets only.
