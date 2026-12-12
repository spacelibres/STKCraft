# Installed Ansys STK capability survey

> Status: **Draft (black-box inventory, pending runtime verification)**
> Machine: this machine (Windows x64)
> Date: 2026-11-10
> Baseline reference: [target-app-parity.md](target-app-parity.md) (its baseline is STK 13.1.0; this machine is 11.6.0, see the discrepancy note below)

## Summary

This machine has **STK 11.6.0 x64** installed (registry `DisplayVersion = 11.6.0`,
`DisplayName = "STK 11 x64"`), under `C:\Program Files\AGI\STK 11\`, plus `STK Analyzer`,
`SEET`, `STK Parallel Computing`, `STK Engine` resources, `DSIM`, several data/connectivity
plugins, and MATLAB / Model Center connectors.

**Note**: this is not the 13.1.0 (Ansys 2026 R1) baseline used by
[target-app-parity.md](target-app-parity.md). 11.x is an earlier version line (pre-Ansys
acquisition, still the "base product + plugins/add-ons" packaging, before the 12.3
Pro/Premium/Enterprise tiers). Any numeric comparison must record the STK version and must not
be treated as equivalent to 13.1.0.

## Clean-room statement (how this was surveyed, and what was not done)

This report uses exactly two classes of evidence, both within the clean-room black-box boundary:

1. **Directory and filename enumeration** (`ls` of top-level and key subdirectories; no file was opened).
2. **Windows registry metadata** (installed component names, version values, install paths; no license file contents were read).

**Not done** (red lines, out of scope here):

- No file contents inside the install directory were read (`.xml`/`.htm`/`.dat`/`.lic`/`.bsp`/`.jar` etc. are filename-only).
- No binary was disassembled or string-extracted.
- No icon, texture, ephemeris, sample scenario, help text, or license file was copied.
- No STK-generated file was committed.

Therefore every entry below is **filename/registry-level existence evidence**, not proof of
**licensed and working at runtime**. "A documentation folder exists" ≠ "the feature is purchased
and enabled". Authorization can only be confirmed through the STK runtime (Help ▸ About /
License Manager), or by the owner reviewing the license (whose file contents are not readable by rule).

## Install facts

| Item | Value | Evidence |
|---|---|---|
| Product name | STK 11 x64 | `HKLM\SOFTWARE\AGI\STK\11.0` → `DisplayName` |
| Version | **11.6.0** | `DisplayVersion` |
| TETK version | 1.0 | `TETKversion` |
| Install home | `C:\Program Files\AGI\STK 11\` | `InstallHome` |
| Binary folder | `C:\Program Files\AGI\STK 11\bin` | `STKBinaryFolder` |
| License folders | `C:\Program Files (x86)\AGI\Licenses\` and `C:\Program Files\AGI\Licenses\` | `ProductLicenseFolder` / `ProductLicenseFolder64` |
| License Manager | 3.0.21 | `HKLM\SOFTWARE\WOW6432Node\AGI\LicenseManager` |

The main GUI executable is `bin\AgUiApplication.exe` (`bin\STK.lnk` points to it); `bin\Viewer.lnk`
points to the Viewer. The `Modules` directory is empty; module licensing is not expressed there
(authorization comes from the license file plus the runtime Product page).

## Installed components / plugins (registry enumeration)

| Component | Notes |
|---|---|
| STK 11 (core) | scenario, object model, propagation, access, graphics, reporting |
| STK Analyzer 11 x64 | parametric/trade studies, DOE (Model Center integration) |
| STK Space Environment and Effects Tool (SEET) 11 x64 | space environment & effects |
| STK Parallel Computing 11 | parallel computation |
| STK Engine Deployment Resources 11 x64 | headless engine deployment resources |
| STK Distributed Simulation (DSIM) 11 | DIS / HLA distributed simulation |
| STK Planetary Data Supplement 11 x64 | planetary data supplement |
| STK Local Help System 11 x64 | local help |
| STK ArcGIS REST Plugin 11 | ArcGIS basemaps/services |
| STK CZML Exporter Plugin 11 x64 | Cesium CZML export |
| STK Navigation Files Plugin 11 x64 | navigation files (GPS/ephemeris etc.) |
| STK Spectrum Analyzer Plugin 11 x64 | spectrum analysis |
| STK Web Map Service Plugin 11 x64 | WMS basemaps |
| STK Model Center Plug-in 11 (WOW64) | Model Center integration (with Analyzer) |
| Matlab Connector | `HKLM\SOFTWARE\AGI\Matlab` |
| RT3 | `HKLM\SOFTWARE\AGI\RT3` (3D scene/visualization) |

## Top-level directory structure (names only)

`bin`, `Connect`, `Data`, `Help`, `Modules`, `Plugins`, `Prefs`, `SpEnv`, `STKData`,
`STKAnalyzer`, `STK_Engine_Resources x64`, `CodeSamples`, `Agreements`.

## Capability inventory (by domain)

> Each parenthesized item is an **evidence filename/directory name**; confidence is "name-level
> existence", not runtime-verified.

### 1. Object model (`Help/Content/stk/ObjectMap_*.htm`)

Scenario, Planet, Star, Satellite, Aircraft, GroundVehicle, Ship, Missile, Rocket, GreatArc
Vehicle, Facility, Target, AreaTarget, LineTarget, Place, Sensor, Radar, Receiver, Transmitter
(Xmtr), Antenna, CommSys, Constellation, Chain, CoverageDefinition, CoverageFOM,
AttitudeCoverage, AttitudeCoverageFOM, Volumetric, MTO (multi-track object), AdCAT, Calendar (cat).

### 2. Propagators (`vehSat_orbitProp_*.htm` + `bin/*.dll`)

- TwoBody (with J2, J4); J2Perturbation; 11Param.
- HPOP (high-precision, `AgVeHPOP.dll`); LOP (long-term, `vehSat_orbitProp_LOP.htm`).
- SGP4/SDP4 family: `AgAsCssiSGP4.dll`, `AgAsAFSPCSGP4.dll`, `AgAsAFSPCSGP4_V7.dll`,
  `AgAsAFSPCSP_5_4_1/5_4_2.dll`, `AgAsAFSPCSP_V7.dll`, `AgAsUserExtSGP4.dll` (user-extensible SGP4).
- GPS (`AgAsGPS.dll`), SP3, SPICE (`AgAsSpkEphem.dll`), JPL DE (`AgAsJPLDE.dll`), real-time/external
  ephemeris, GreatArc, Ballistic (Rocket), SimpleAscent (Rocket).

### 3. Coordinate types and reference frames (`vehSat_coordType_*.htm`, `referenceframes*.htm`)

- Coordinate types: Cartesian, Classical, DelaunayVariable, Equinoctial, Geodetic, MixedSpherical,
  Spherical, TargetAsymptote.
- Reference frames: central-body, vehicle, sensor pointing, VGT (Vector Geometry Tool, `AgVGT.dll`),
  CRDN coordinate/attitude framework (`AgCrdn.dll`).
- Precession/nutation data (`STKData/ICRF/`): IAU2000A (7 `.dat/.bdat`) and IAU2006 (6 `.dat/.bdat`) series.

### 4. Access / coverage / chains / constellations

Access (`accessComponents.html`, `AgAt.dll`), Coverage (`AgCov.dll`), Chains (`AgChain.dll`),
Constellation (`AgUiConstellationPages.dll`), CommSys and Deck Access (`DeckAccessAdv.htm`),
collocation (`AgUtCollocationCore.dll`).

### 5. Sensors / RF / radar / EOIR

Sensor (`AgSensor.dll`), Radar (`AgSTKRadar.dll`), Receiver/Transmitter/Antenna (`AgSTKAntenna.dll`),
EM propagation (`AgSTKEMPropagation.dll`), comm systems (`AgSTKComm*.dll`), spectrum analyzer
plugin, EOIR (`AgUiEOIRPages.dll`).

### 6. Attitude (`attitude`, `AttitudeCoverage`)

Attitude files, torques, attitude coverage objects, `AgAttSim.dll`.

### 7. Space environment (SEET)

`AgStkSpEnv.dll`, `AgStkSpEnvGfx.dll`, `SpEnv/ModelDatabases`.

### 8. Astrogator (`AgGator.dll`, `AgStkGator.dll`, `AgUiGDE.dll`)

`STKData/Astrogator/` has `Calculation_Objects`, `Propagators`, `MCS_Segments`,
`Stopping_Conditions`; `Plugins/` has `Astrogator Script Driver.xml`, `AstrogatorOptimizer.xml`.

### 9. Optimization / search / trade studies

- Numerical optimization: IPOPT (`AgSearchIPOPT.dll`, `AgUtNumericalOptIPOPTAdapter.dll`),
  SNOPT (`AgSearchSNOPT.dll`, `AgUtNumericalOptSNOPTAdapter.dll`), bisection (`AgSearchBisection.dll`).
- STK Analyzer: DOE / trade studies / parametric scans, Model Center integration.

### 10. Scheduler / SOLIS / RT3

`scheduler`, `solis` help folders; `rt3` help folder plus `AgRt3*.dll`, `RT3-Plugins.xml`.

### 11. Graphics / terrain / GIS / visualization

- Rendering: OpenGL (`AgGxRendererGL.dll`), `AgGx*` family (scene, terrain, imagery, overlays, markers).
- 3D formats: glTF (`AgGx3dGltf.dll`), COLLADA (`AgGx3dColladaLoader.dll`), 3D Tiles (`AgUt3DTiles.dll`).
- Terrain: DTED (`AgAsDtedConvert.exe`), PDTT, `AgGx3dTerrainCreate.exe`.
- Imagery: chunked imagery, BingMaps (`AgGxPI3dTerrainImageUserBingMaps.dll`).
- GIS: GDAL (`AGI_gdal1101.dll`), PROJ (`AGI_proj.dll`), GeoTIFF (`AGI_geotiff.dll`), KML (`AgUtKml.dll`),
  Shapefile (`AgAsGisShpFile.dll`), `ogr2ogr/ogrinfo/gdal_translate` tools.
- Markers: MIL-STD-2525 (`AgGxCreate2525Marker.exe`), custom markers.
- Video: `AgGxVideo.dll` + FFmpeg runtimes (`avcodec/avformat/avutil`).
- Visualization Objects (`STKData/VO/`): `3DTilesets`, `Globes`, `Clouds`, `Markers`, `Models`,
  `Textures`, `stars.mag.data`.

### 12. Data (`STKData/`, names only)

- **Central bodies (31)** (`CentralBodies/`): Sun, Mercury, Venus, Earth, Moon, Mars, Phobos, Deimos,
  Jupiter, Io, Europa, Ganymede, Callisto, Saturn, Titan, Rhea, Dione, Tethys, Enceladus, Iapetus,
  Hyperion, Mimas, Phoebe, Uranus, Titania, Neptune, Triton, Pluto, Charon, Ceres, Ariel.
- **SPICE kernels** (`Spice/`): `planets.bsp`, `ceres/jupiter/mars/neptune/pluto/saturn/uranus.bsp` (plus `ReadMe`).
- **IAU precession/nutation** (`ICRF/`): IAU2000A and IAU2006 `X/Y/S/XYS(.dat/.bdat)` series.
- **Comm models** (`Comm/SrcModFiles`); **Astrogator** (above); **VO** (above).

### 13. Automation / programming interfaces

| Interface | Evidence |
|---|---|
| Connect (TCP command channel) | `CONNECT.exe`, `ConnectConsole.exe`, `AgConnect.dll`, `Connect/Includes/AgConnect.h` (C API), Java, PERL (`Stk.pm`) |
| COM / STK X (ActiveX) | `STKX.dll`, `STKXNewUser.exe`, `STKXTest.exe`, `AgSTKX*.dll` |
| Java API | `agi.stk*.jar` (core/objects/astrogator/graphics/ui/util/vgt/stkx) + `AgJNI*.dll` |
| .NET | `Primary Interop Assemblies`, `AGI.Presentation.Controls.dll` |
| MATLAB | `mexConnect.mexw64`, `AgFlightMATLAB.dll`, `bin/Matlab/`, `AgMatlabAPI_Prefs.dll` |
| STK Engine (headless) | `AgSTKEngine.dll`, `AgSTKServerEngine.dll`, `AgStkBroker.dll`, `STK_Engine_Resources x64` |
| Scripting | `AgScript*.dll`, `AgSlang.dll` (S/Lang) |
| Parallel | `AgStkParallel.dll` |
| DSIM | `AgRtDIS.dll`, `AgRtMakHLA13/1516/1516E.dll`, `vlDIS/vlHLA*.dll` |

## Comparison with local STKCraft computations

This STK install is used for owner-run numeric comparison (see
[target-app-parity.md](target-app-parity.md#与-stk-数值对比owner-run-oracle)). Every comparison
must record the STK version (this machine: 11.6.0, not 13.1.0). Comparable capabilities → local crates:

| STK capability | Local implementation | Suggested comparison (synthetic scenario + CSV export) |
|---|---|---|
| Time scales / leap seconds | `crates/time` | TAI/UTC/GPS/TT/TDB conversions; 2016-12-31 and 2027-05-19/20 boundaries |
| Coordinates / frames / VGT | `crates/frames` | ICRF↔ITRF, IAU2000A/2006 precession-nutation, vector/angle computations |
| TwoBody/J2/J4 propagators | `crates/astro` | 7-day position/velocity pointwise comparison (tolerance targets in parity doc) |
| HPOP | `crates/astro` (HPOP) | same sample 7 days, 100 m/day target (pending) |
| SGP4 | `crates/astro` (SGP4) | Vallado test set + same-TLE comparison |
| Ephemeris SPK/JPLDE/SP3 | `crates/ephem` | same kernel / same SP3 interpolation comparison |
| Access / coverage / chains | `crates/access` | facility-satellite access windows, event times and durations |
| Reporting | `crates/report` | same-field output value comparison |
| CCSDS / `.sc` import | `crates/formats` | parse result vs STK object reconstruction |
| Connect / control channel | `crates/automation`, `crates/engine` | no-dialog programmatic calls; consistent behavior across the three channels |

**Tolerances are written before measuring** (parity doc convention): TwoBody < 1e-9 km/day;
J2 < 1e-6; SGP4 vs reference < 1e-6 km; HPOP vs STK < 100 m/day (target, pending). Until the owner
runs the oracle, no "matches STK numerically" claim holds.

## Pending verification

1. **Licensed modules**: which modules are licensed can only be confirmed via the runtime Product
   page / License Manager (license file contents are not readable).
2. **Menu catalog**: the measured 540-command catalog (the "menu catalog oracle" flow from milestone
   M0) has not been run; this report contains no menu-level catalog.
3. **Numerics**: all numeric comparisons remain `unverified` until the owner-run oracle records them
   as `measured` (with sample size and tolerance).
4. **Exact release info**: the 11.6.0 release date / corresponding Ansys R version is unverified
   (11.x is a pre-Ansys-acquisition version line).

## Revision history

- 2026-11-10 — Initial: black-box capability survey from directory/filename enumeration and registry
  metadata; no install file contents read; no runtime verification performed.
