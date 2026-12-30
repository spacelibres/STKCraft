# Azimuth and Sun ground elevation

2026-12-31 · P2fb · [中文](../access-angles.md)

Expand **Angle limits** in Access. Enable each limit at the desired endpoint, enter degrees and compute. Add the result to the timeline. Hover over a track to inspect its limits or select a window to move the 3D view to the same instant. The web client replays saved tracks. Public calls and authorized projects use the same Rust solver.

## Limit both ends of a link

These sample arguments for `access.compute` require a site and satellite with matching names and the pinned kernels. The site looks within 30° of north while the solar centre is at least 6° below the local horizon. The satellite also tests its own direction toward the site. Every constraint must hold simultaneously. An empty set of windows is a valid result.

```json
{
  "from": "Site",
  "to": "ISS (ZARYA)",
  "startMinutes": 0,
  "stopMinutes": 30,
  "constraints": [
    "los",
    {"type":"azimuth","endpoint":"from","minDeg":330,"maxDeg":30},
    {"type":"azimuth","endpoint":"to","maxDeg":180},
    {"type":"sunGroundElevation","endpoint":"from","maxDeg":-6,"sunSource":"de440s"}
  ]
}
```

- Specify `endpoint` as `from` or `to` and at least one inclusive bound. Azimuth defaults to 0° through 360°. Decreasing limits wrap across 0°. Both 0° and 360° designate the same direction. Equal limits select just one direction. An undefined azimuth fails the test.
- Sites, targets and their sensors measure from geodetic north toward east. A spacecraft or its sensor starts at the projection of inertial velocity onto the plane normal to the geocentric radius. Positive rotation follows the right-hand rule about nadir. Rotate the inertial velocity vector before projection. A rotating-frame derivative would change the reference. See [STK angle constraints](https://help.agi.com/stk/Content/stk/constraints-07.htm).
- Sun ground elevation defaults to −90° through 90° and requires ordered bounds. It measures the geometric solar centre above the site's geodetic horizon, independently of the satellite elevation mask. A spacecraft endpoint is invalid. The separate vehicle Sun elevation angle in local orbital axes remains unsupported. See [STK Sun constraints](https://help.agi.com/stk/Content/stk/constraints-02.htm).
- Missing verified DE440s or naif0012.tls fails the default request. Use the low-precision `analyticPreview` only when explicitly requested. All [lighting](lighting-times.md) and Sun elevation tests in one solve share a source. Add `los` for Earth obstruction when needed.

## Save and verify

Use paired degrees in timeline filters. This example maps to `filters.fromAzimuthDeg=[330,30]`, `filters.toAzimuthDeg=[0,180]`, `filters.lighting.fromGroundElevationDeg=[-90,-6]`, `filters.lighting.sunSource="de440s"` and `filters.los=true`. Use `filters.lighting.toGroundElevationDeg` for a destination site. Existing projects remain readable. New fields need a compatible reader. The shared direction adapter changed the input fingerprints of three formulas. Recompute older replies from the source project if verification fails.

Check the ordered `constraints`, `geometry.angles`, `geometry.lighting` and event indices under `stateContext.access`. Each probe counts distinct endpoints once per type. For noncoincident endpoints `azimuthTests` includes the orbital subset `orbitalAzimuthTests`. Site solar tests use `sunGroundElevationTests`. Zero counts are omitted. Send the same constraints and `expectedContextSha256` with access and AER reports to reject stale results.

The model uses simultaneous geometric directions in TAI and omits light time and refraction. The search checks both edges along the shorter sampled azimuth arc or between solar elevations, subdividing potential crossings. Reversals, fast rotation, grazing events and windows shorter than the tolerance can escape detection. The Lean theorem `Stkcraft.angle_access` covers real interval relations only. Floating-point behaviour, frame conversions and discovery completeness remain unproved. Numerical agreement with STK remains unmeasured.
