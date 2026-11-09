> **Last reviewed:** 2026-11-09 · **Last updated:** 2026-11-09 · **Change:** major · **Status:** audit in progress

# Astronomy and illumination accuracy

Mission analysis and visual presentation must use the same time, reference frame and celestial states, but screen brightness is not a solar-panel incidence angle or power estimate. Current outputs must not be treated as validated high-accuracy mission analysis.

| Area | Established current state | Remaining work |
|---|---|---|
| Time | Internal time is TAI; UTC conversion preserves fractions and validates historical leap seconds, and UTC before 1972 returns an error. J2000 and Earth rotation use the correct reference epoch. The UTC leap-second table is versioned. [CGPM 2026 resolution 5](https://www.bipm.org/en/cgpm-2026/resolution-5) makes continuous UTC effective on 2027-05-20. | Continue independently verifying TT, TDB, UT1 and polar-motion boundaries, EOP coverage and actual errors; TDB remains approximate. |
| Body parameters | The eight planet reference ellipsoids are shared by the visual surface and ground objects. The J2000 rotation epoch and planetary pole matrix order have been corrected; the catalog scalar radii still need individually defined meanings. | Compare mass, gravity parameters, uncertainty and natural-satellite three-axis shapes to [JPL planetary physical parameters](https://ssd.jpl.nasa.gov/planets/phys_par.html); do not use mean radius as a ground shape. |
| Sun direction | The default solar ephemeris is a low-precision analytical model. A geometric function computes direction and incidence from same-frame, same-epoch observer and Sun positions and rejects missing or invalid inputs. | Measure errors against real ephemerides and independent reference cases; specify light-time and aberration conventions. |
| Solar occultation and panels | The existing HPOP shadow is a cylindrical Earth-shadow approximation; no independently validated panel-illumination or power model exists. | Implement and validate finite solar extent, umbra/penumbra, attitude and panel incidence. |
| Rendering | Body brightness uses the geometric direction plus an artistic ambient term; Saturn rings use a licensed radial texture derived from NASA imagery; its radial mapping and two-sided lighting are illustrative. Celestial surfaces now use a dielectric GGX microfacet model in WGSL, with illustrative roughness and ambient light; transparent rings retain a separate approximate material. | Add sourced configurable PBR materials, linear-space transparent blending and suitable solar lighting, and verify the physical radial mapping. |

The geometric incidence angle follows [NAIF's illumination convention](https://naif.jpl.nasa.gov/pub/naif/toolkit_docs/C/cspice/ilumin_c.html): angle between the outward normal and the direction from the surface to the Sun. The function excludes light-time, aberration, refraction, eclipses and energy models; its accuracy cannot exceed its input positions and attitude.

The execution sequence and acceptance checks are in the [plan](../superpowers/plans/2026-11-09-astronomy-lighting-and-pbr.md).

The PBR foundation follows the [Khronos glTF 2.0 material specification](https://registry.khronos.org/glTF/specs/2.0/glTF-2.0.html): base color is sRGB decoded and dielectric GGX reflection is approximated in linear space. The uniform roughness 0.82, nonmetal reflection and ambient light are not measured properties. Normal, roughness and metallic maps, calibrated solar irradiance, eclipses and atmospheric scattering are not yet implemented.

The eight planetary reference ellipsoids (equatorial / polar radius, km) use [NAIF pck00011 IAU 2015 values](https://naif.jpl.nasa.gov/pub/naif/generic_kernels/pck/pck00011.tpc): Mercury 2440.53 / 2438.26, Venus 6051.8 / 6051.8, Mars 3396.19 / 3376.20, Jupiter 71492 / 66854, Saturn 60268 / 54364, Uranus 25559 / 24973, Neptune 24764 / 24341. Earth uses WGS84 6378.137 / 6356.752314245 km to match the existing geodetic frame; NAIF Earth values differ slightly. Gas-planet ellipsoids are reference shapes, not solid ground. Natural satellites may still use approximate mean-radius spheres.
