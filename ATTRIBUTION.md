# Asset attribution

Every non-code asset in this repository (images, icons, fonts, textures, star catalogs, sample
scenarios) is listed here with its author, source and licence. `cargo xtask assets` (part of
`cargo xtask ci`) fails if an asset file is missing from this table.

**Policy (mandatory):** STKCraft contains **no Ansys, AGI, ESA, NASA or other third-party
iconography, imagery, artwork, star catalogs, terrain, ephemeris files or sample scenarios that
are not openly licensed.** Every asset is original work by STKCraft contributors or third-party
material under an open licence (OSI open source, public domain / CC0, or Creative Commons that
allows redistribution). Screenshots of Ansys STK are never committed. Font files are not added
here: shared fonts live in [storytold/craft-fonts](https://github.com/storytold/craft-fonts), an
optional runtime input. The STKCraft wordmark and app icon are original project marks; they are
licensed with the project under MIT OR Apache-2.0 unless a `LICENSE-brand.txt` says otherwise.

Generated-in-code assets are original and have no file to list:
- the procedural Earth and star field (`crates/render/src/globe.rs`, `stars.rs`);
- the sample scenario (`crates/engine/src/sample.rs`);
- Access, AER and orbit chart marks and raster labels drawn by STKCraft contributors in
  `crates/report/src/plot.rs`, `access.rs`, `aer/plot.rs` and `orbit.rs` (MIT OR Apache-2.0).
- the 2D map graticule and coastlines derived from public-domain Natural Earth data (to be
  recorded here when the first coastline file is committed).

| Asset | Author | Source | Licence | Notes |
|---|---|---|---|---|
| `crates/modules/src/propagation/egm96.rs` | Lemoine et al., joint GSFC/NIMA EGM96, NASA/TP-1998-206861 | [ICGEM EGM96.gfc](https://icgem.gfz.de/getmodel/gfc/971b0a3b49a497910aad23cd85e066d4cd9af0aeafe7ce6301a696bed8570be3/EGM96.gfc) | LicenseRef-Public-Domain | Numeric model parameters only. GM, reference radius and 42 static C/S pairs through degree and order 8. File SHA-256 `5247a9e9c316dd2c8f8fd491d53be0e163cb5cb3676b021754240cc9e44cb43b`. No software, imagery or report text. |
| `assets/icons/ui-*.svg` (63 files) | STKCraft contributors | Original 24-unit control drawings | MIT OR Apache-2.0 | Single-colour SVG shared by the Rust interfaces. |
| `assets/icons/circle-check.svg` | Lucide contributors | https://registry.npmjs.org/lucide-static/-/lucide-static-1.49.0.tgz#icons/circle-check.svg | ISC AND MIT | SVG from lucide-static 1.49.0. |
| `assets/icons/circle-help.svg` | Lucide contributors | https://registry.npmjs.org/lucide-static/-/lucide-static-1.49.0.tgz#icons/circle-help.svg | ISC AND MIT | SVG from lucide-static 1.49.0. |
| `assets/icons/clock.svg` | Lucide contributors | https://registry.npmjs.org/lucide-static/-/lucide-static-1.49.0.tgz#icons/clock.svg | ISC AND MIT | SVG from lucide-static 1.49.0. |
| `assets/icons/crosshair.svg` | Lucide contributors | https://registry.npmjs.org/lucide-static/-/lucide-static-1.49.0.tgz#icons/crosshair.svg | ISC AND MIT | SVG from lucide-static 1.49.0. |
| `assets/icons/download.svg` | Lucide contributors | https://registry.npmjs.org/lucide-static/-/lucide-static-1.49.0.tgz#icons/download.svg | ISC AND MIT | SVG from lucide-static 1.49.0. |
| `assets/icons/eye.svg` | Lucide contributors | https://registry.npmjs.org/lucide-static/-/lucide-static-1.49.0.tgz#icons/eye.svg | ISC AND MIT | SVG from lucide-static 1.49.0. |
| `assets/icons/eye-off.svg` | Lucide contributors | https://registry.npmjs.org/lucide-static/-/lucide-static-1.49.0.tgz#icons/eye-off.svg | ISC AND MIT | SVG from lucide-static 1.49.0. |
| `assets/icons/file-plus.svg` | Lucide contributors | https://registry.npmjs.org/lucide-static/-/lucide-static-1.49.0.tgz#icons/file-plus.svg | ISC AND MIT | SVG from lucide-static 1.49.0. |
| `assets/icons/folder-open.svg` | Lucide contributors | https://registry.npmjs.org/lucide-static/-/lucide-static-1.49.0.tgz#icons/folder-open.svg | ISC AND MIT | SVG from lucide-static 1.49.0. |
| `assets/icons/house.svg` | Lucide contributors | https://registry.npmjs.org/lucide-static/-/lucide-static-1.49.0.tgz#icons/house.svg | ISC AND MIT | SVG from lucide-static 1.49.0. |
| `assets/icons/maximize-2.svg` | Lucide contributors | https://registry.npmjs.org/lucide-static/-/lucide-static-1.49.0.tgz#icons/maximize-2.svg | ISC AND MIT | SVG from lucide-static 1.49.0. |
| `assets/icons/moon.svg` | Lucide contributors | https://registry.npmjs.org/lucide-static/-/lucide-static-1.49.0.tgz#icons/moon.svg | ISC AND MIT | SVG from lucide-static 1.49.0. |
| `assets/icons/orbit.svg` | Lucide contributors | https://registry.npmjs.org/lucide-static/-/lucide-static-1.49.0.tgz#icons/orbit.svg | ISC AND MIT | SVG from lucide-static 1.49.0. |
| `assets/icons/palette.svg` | Lucide contributors | https://registry.npmjs.org/lucide-static/-/lucide-static-1.49.0.tgz#icons/palette.svg | ISC AND MIT | SVG from lucide-static 1.49.0. |
| `assets/icons/pause.svg` | Lucide contributors | https://registry.npmjs.org/lucide-static/-/lucide-static-1.49.0.tgz#icons/pause.svg | ISC AND MIT | SVG from lucide-static 1.49.0. |
| `assets/icons/play.svg` | Lucide contributors | https://registry.npmjs.org/lucide-static/-/lucide-static-1.49.0.tgz#icons/play.svg | ISC AND MIT | SVG from lucide-static 1.49.0. |
| `assets/icons/plus.svg` | Lucide contributors | https://registry.npmjs.org/lucide-static/-/lucide-static-1.49.0.tgz#icons/plus.svg | ISC AND MIT | SVG from lucide-static 1.49.0. |
| `assets/icons/radar.svg` | Lucide contributors | https://registry.npmjs.org/lucide-static/-/lucide-static-1.49.0.tgz#icons/radar.svg | ISC AND MIT | SVG from lucide-static 1.49.0. |
| `assets/icons/redo-2.svg` | Lucide contributors | https://registry.npmjs.org/lucide-static/-/lucide-static-1.49.0.tgz#icons/redo-2.svg | ISC AND MIT | SVG from lucide-static 1.49.0. |
| `assets/icons/satellite.svg` | Lucide contributors | https://registry.npmjs.org/lucide-static/-/lucide-static-1.49.0.tgz#icons/satellite.svg | ISC AND MIT | SVG from lucide-static 1.49.0. |
| `assets/icons/save.svg` | Lucide contributors | https://registry.npmjs.org/lucide-static/-/lucide-static-1.49.0.tgz#icons/save.svg | ISC AND MIT | SVG from lucide-static 1.49.0. |
| `assets/icons/search.svg` | Lucide contributors | https://registry.npmjs.org/lucide-static/-/lucide-static-1.49.0.tgz#icons/search.svg | ISC AND MIT | SVG from lucide-static 1.49.0. |
| `assets/icons/settings.svg` | Lucide contributors | https://registry.npmjs.org/lucide-static/-/lucide-static-1.49.0.tgz#icons/settings.svg | ISC AND MIT | SVG from lucide-static 1.49.0. |
| `assets/icons/sparkles.svg` | Lucide contributors | https://registry.npmjs.org/lucide-static/-/lucide-static-1.49.0.tgz#icons/sparkles.svg | ISC AND MIT | SVG from lucide-static 1.49.0. |
| `assets/icons/sun.svg` | Lucide contributors | https://registry.npmjs.org/lucide-static/-/lucide-static-1.49.0.tgz#icons/sun.svg | ISC AND MIT | SVG from lucide-static 1.49.0. |
| `assets/icons/triangle-alert.svg` | Lucide contributors | https://registry.npmjs.org/lucide-static/-/lucide-static-1.49.0.tgz#icons/triangle-alert.svg | ISC AND MIT | SVG from lucide-static 1.49.0. |
| `assets/icons/undo-2.svg` | Lucide contributors | https://registry.npmjs.org/lucide-static/-/lucide-static-1.49.0.tgz#icons/undo-2.svg | ISC AND MIT | SVG from lucide-static 1.49.0. |
| `assets/icons/zoom-in.svg` | Lucide contributors | https://registry.npmjs.org/lucide-static/-/lucide-static-1.49.0.tgz#icons/zoom-in.svg | ISC AND MIT | SVG from lucide-static 1.49.0. |
| `assets/icons/zoom-out.svg` | Lucide contributors | https://registry.npmjs.org/lucide-static/-/lucide-static-1.49.0.tgz#icons/zoom-out.svg | ISC AND MIT | SVG from lucide-static 1.49.0. |
| `assets/icons/LICENSE-lucide.txt` | Lucide contributors | https://registry.npmjs.org/lucide-static/-/lucide-static-1.49.0.tgz | ISC AND MIT | Original package licence, including MIT notice for Feather-derived icons. |
| `assets/brand/albatross.png` | ArtCraft Team / STKCraft contributors | https://github.com/spacelibres/STKCraft_web/blob/main/public/brand/albatross.png | MIT | Project albatross mark; brand use only. |
| `crates/render/assets/textures/saturn-ring.png` | Solar System Scope | https://commons.wikimedia.org/wiki/File:Solarsystemscope_texture_8k_saturn_ring_alpha.png | CC-BY-4.0 | NASA-imagery-based radial texture; original SHA-1 9b1bb78abcebc4b30fc4436cf44b71a09641f399, resized from 8192x500 to 4096x250. Radial mapping is illustrative. |
| `crates/render/assets/textures/{sun,mercury,venus,earth,mars,jupiter,saturn,uranus,neptune,moon,milkyway}.jpg` | Solar System Scope | https://www.solarsystemscope.com/textures/ | CC-BY-4.0 | Public planet maps derived from NASA imagery; downscaled to 1024x512 (milkyway 2048x1024) with Pillow. |

## Optional native and browser identity

| Input | Owner and source | Rights and distribution |
| --- | --- | --- |
| `icon-white.svg` | spacelibre, [VI master](https://github.com/spacelibres/vi/blob/b9d766e3eb4dd8cef87d97f5792703ecab24a2b2/skills/spacelibre-vi/assets/icon-white.svg), SHA-256 `91e2e044a633df1b388040d425345f1737776da53d6fde3c0bb8bb581886fa79` | Optional external input supplied by an authorized owner. No copy bundled or redistribution licence asserted. The browser masthead and dark desktop theme retain the original white ink. |
| `icon-navy.svg` | spacelibre, [VI master](https://github.com/spacelibres/vi/blob/b9d766e3eb4dd8cef87d97f5792703ecab24a2b2/skills/spacelibre-vi/assets/icon-navy.svg), SHA-256 `42da2ed4c0bac6900e1b444de64db223f7981e67e607aed0f8b2b022b46d5728` | Optional external owner-supplied master for the light desktop theme. Retains the original navy ink. No copy bundled or redistribution licence asserted. |

## Standards documents, kernels and reference data

These are not shipped assets, but they need a licence note all the same.

| Item | Author | Source | Licence / terms | Notes |
|---|---|---|---|---|
| CCSDS standards corpus (496 PDFs, local only) | CCSDS | https://ccsds.org/ | CCSDS publication terms; development reference only | Stored under `docs/ccsds_standards/`, git-ignored, never redistributed with the app. Index and SHA-256 in `docs/ccsds-standards.md` / `docs/ccsds-standards.sha256`. |
| NAIF/SPICE kernels (optional download) | NASA/JPL NAIF | https://naif.jpl.nasa.gov/ | NAIF rules: unmodified kernels may be redistributed with attribution | Not committed; downloaded with a pinned SHA-256 and the original attribution preserved. |
| Earth-orbit HPOP force parameters | JPL Solar System Dynamics, NAIF and IAU | [DE440 GM](https://naif.jpl.nasa.gov/pub/naif/generic_kernels/pck/gm_de440.tpc), [IAU 2015 B3](https://www.iau.org/static/resolutions/IAU2015_English.pdf), [JPL constants](https://ssd.jpl.nasa.gov/astro_par.html) | Numerical facts only | Sun and Moon GM, nominal Sun radius and irradiance, AU and speed of light. [Model identities](docs/en/module-assembly.md) pin the source files. No kernel text, software or images included. |
| Optional historical solar and planetary indices | GFZ Helmholtz Centre for Geosciences, Niemegk Observatory. F10.7 from DRAO and Natural Resources Canada | [GFZ data](https://kp.gfz.de/en/data), [terms and sources](https://kp.gfz.de/app/format/Kp_ap_Ap_SN_F107_format.txt), [Matzka et al. 2021](https://doi.org/10.1029/2020SW002641) | CC-BY-4.0 | Fobs, Ap and ap only. Local inputs, derived means and selected indices. No redistributed files or sunspot numbers. |
| UTC policy v1 numeric transitions | IERS historical offsets via NASA/JPL NAIF | [STKCraft-time 0.2.10 attribution](https://github.com/spacelibres/STKCraft-time/blob/6bf24b632d9e8889a73df5fca00e5ee97fa6dd06/ATTRIBUTION.md) | MIT library, separate NAIF kernel terms | The build extracts effective dates and integer offsets and checks their identity against the previous policy. No kernel text is copied into the repository or emitted as a runtime resource. |
| Spherical coordinates, WGS84 and selected SPK records | STKCraft-Geocalc | [0.2.16 attribution](https://github.com/spacelibres/STKCraft-Geocalc/blob/f256d21f62fcc419d6c34bc2ea94d46f6d2562bb/ATTRIBUTION.md) | MIT | Rust dependency only. No fixtures, imagery or kernels imported. |
| nyx-space, ANISE, hifitime (reference only) | Nyx Space | https://github.com/nyx-space | AGPL-3.0 / MPL-2.0 | Not dependencies, not linked, not vendored; see `docs/adr/0002-ccsds-first-and-spice-kernels.md`. |

## README screenshots

The desktop captures show the native STKCraft demo in Simplified Chinese and English. Both READMEs also show the same unmodified Chinese web capture from build 0.1.149, taken in Chrome using a local Rust test service, the synthetic relay scenario below and zero default Earth orientation parameters. The two constellation views use build 0.1.141 with the demo stations selected by a local capture harness and the default zero EOP warning visible. The chain views use build 0.1.147 with a local Rust harness, synthetic West and East facilities, GPS BIIR-5, ISS and the same zero EOP warning. Other views use build 0.1.116 with IERS Bulletin A predictions for 2026-11-08. All use the supplied historical elements. No project files, private accounts, credentials or external application windows appear. The images illustrate the user interface. They do not certify model accuracy.

The interface is original project work with the icon credits above. The globe, map, background and Saturn views incorporate the [Solar System Scope textures](https://www.solarsystemscope.com/textures/) credited above, projected and shaded by the renderer under [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). The optional monochrome mark appears in the running application for product identification. The captures grant no separate trademark rights and do not package a logo master.

| Capture | Credit | Source | Licence | View |
|---|---|---|---|---|
| `docs/screenshots/zh-constellation.png` | STKCraft contributors and Solar System Scope | [STKCraft desktop](apps/stkcraft) | CC-BY-4.0 | Constellation members (Chinese) |
| `docs/screenshots/en-constellation.png` | STKCraft contributors and Solar System Scope | [STKCraft desktop](apps/stkcraft) | CC-BY-4.0 | Constellation members (English) |
| `docs/screenshots/zh-chain.png` | STKCraft contributors and Solar System Scope | [STKCraft desktop](apps/stkcraft) | CC-BY-4.0 | Live 3D relay links, inspector and sampled duration routing (Chinese) |
| `docs/screenshots/web-chain.png` | STKCraft contributors and Solar System Scope | [STKCraft web](apps/stkcraft-web) | CC-BY-4.0 | Relay links with three floating result lanes |
| `docs/screenshots/en-chain.png` | STKCraft contributors and Solar System Scope | [STKCraft desktop](apps/stkcraft) | CC-BY-4.0 | Live 3D relay links, inspector and sampled duration routing (English) |
| `docs/screenshots/zh-lighting.png` | STKCraft contributors and Solar System Scope | [STKCraft desktop](apps/stkcraft) | CC-BY-4.0 | Historical ISS sample with DE440s sunlight, penumbra and umbra (Chinese) |
| `docs/screenshots/en-lighting.png` | STKCraft contributors and Solar System Scope | [STKCraft desktop](apps/stkcraft) | CC-BY-4.0 | Historical ISS sample with DE440s sunlight, penumbra and umbra (English) |
| `docs/screenshots/web-lighting.png` | STKCraft contributors and Solar System Scope | [STKCraft web](apps/stkcraft-web) | CC-BY-4.0 | Local historical ISS sample after selecting an umbra interval |
| `docs/screenshots/web-lighting-access.png` | STKCraft contributors and Solar System Scope | [STKCraft web](apps/stkcraft-web) | CC-BY-4.0 | Local historical ISS and GPS sample with three access tracks filtered by illumination at the ISS |
| `docs/screenshots/web-angles.png` | STKCraft contributors and Solar System Scope | [STKCraft web](apps/stkcraft-web) | CC-BY-4.0 | Local historical ISS and GPS sample with three access tracks filtered by orbital azimuth at the ISS |
| `docs/screenshots/web-access-time.png` | STKCraft contributors and Solar System Scope | [STKCraft web](apps/stkcraft-web) | CC-BY-4.0 | Local historical ISS and GPS sample with synthetic endpoint schedules and a duration filter |
| `docs/screenshots/web-intervals.png` | STKCraft contributors and Solar System Scope | [STKCraft web](apps/stkcraft-web) | CC-BY-4.0 | Interval export on the same historical ISS and GPS sample with synthetic schedules |
| `docs/screenshots/zh-earth.png` | STKCraft contributors and Solar System Scope | [STKCraft desktop](https://github.com/spacelibres/STKCraft/tree/c7fee5f456d78ca572604951a5c803330ad3b2c7/apps/stkcraft) | CC-BY-4.0 | Earth and ISS |
| `docs/screenshots/zh-timeline.png` | STKCraft contributors and Solar System Scope | [STKCraft desktop](https://github.com/spacelibres/STKCraft/tree/c7fee5f456d78ca572604951a5c803330ad3b2c7/apps/stkcraft) | CC-BY-4.0 | Station passes |
| `docs/screenshots/zh-ground-track.png` | STKCraft contributors and Solar System Scope | [STKCraft desktop](https://github.com/spacelibres/STKCraft/tree/c7fee5f456d78ca572604951a5c803330ad3b2c7/apps/stkcraft) | CC-BY-4.0 | Ground tracks |
| `docs/screenshots/zh-access.png` | STKCraft contributors and Solar System Scope | [STKCraft desktop](https://github.com/spacelibres/STKCraft/tree/c7fee5f456d78ca572604951a5c803330ad3b2c7/apps/stkcraft) | CC-BY-4.0 | Access windows |
| `docs/screenshots/zh-orbit-report.png` | STKCraft contributors and Solar System Scope | [STKCraft desktop](https://github.com/spacelibres/STKCraft/tree/c7fee5f456d78ca572604951a5c803330ad3b2c7/apps/stkcraft) | CC-BY-4.0 | ICRF orbit report |
| `docs/screenshots/zh-saturn.png` | STKCraft contributors and Solar System Scope | [STKCraft desktop](https://github.com/spacelibres/STKCraft/tree/c7fee5f456d78ca572604951a5c803330ad3b2c7/apps/stkcraft) | CC-BY-4.0 | Saturn and moons |
| `docs/screenshots/en-earth.png` | STKCraft contributors and Solar System Scope | [STKCraft desktop](https://github.com/spacelibres/STKCraft/tree/c7fee5f456d78ca572604951a5c803330ad3b2c7/apps/stkcraft) | CC-BY-4.0 | Earth and ISS |
| `docs/screenshots/en-timeline.png` | STKCraft contributors and Solar System Scope | [STKCraft desktop](https://github.com/spacelibres/STKCraft/tree/c7fee5f456d78ca572604951a5c803330ad3b2c7/apps/stkcraft) | CC-BY-4.0 | Station passes |
| `docs/screenshots/en-ground-track.png` | STKCraft contributors and Solar System Scope | [STKCraft desktop](https://github.com/spacelibres/STKCraft/tree/c7fee5f456d78ca572604951a5c803330ad3b2c7/apps/stkcraft) | CC-BY-4.0 | Ground tracks |
| `docs/screenshots/en-access.png` | STKCraft contributors and Solar System Scope | [STKCraft desktop](https://github.com/spacelibres/STKCraft/tree/c7fee5f456d78ca572604951a5c803330ad3b2c7/apps/stkcraft) | CC-BY-4.0 | Access windows |
| `docs/screenshots/en-orbit-report.png` | STKCraft contributors and Solar System Scope | [STKCraft desktop](https://github.com/spacelibres/STKCraft/tree/c7fee5f456d78ca572604951a5c803330ad3b2c7/apps/stkcraft) | CC-BY-4.0 | ICRF orbit report |
| `docs/screenshots/en-saturn.png` | STKCraft contributors and Solar System Scope | [STKCraft desktop](https://github.com/spacelibres/STKCraft/tree/c7fee5f456d78ca572604951a5c803330ad3b2c7/apps/stkcraft) | CC-BY-4.0 | Saturn and moons |

## Rules for adding an asset

1. Prefer original or code-generated assets; a texture or catalog needs a reason.
2. Public-domain and CC0 material only by default; CC-BY/CC-BY-SA only when the attribution is
   practical and recorded here with the exact source URL.
3. Every file gets a row: asset path, author, source URL, SPDX licence, notes (hash when the file
   came from a dependency or an archive).
4. Never add an asset whose licence is outside the Craft allowlist (see `AGENTS.md`).
5. Add the row in the same change that adds the file; `cargo xtask assets` enforces it.

## Local user-supplied galaxy overview

`assets/user/milky_way.png` in the project resources (or under the configured external resource root) is a user-supplied,
read-only local texture. The owner authorized its use and redistribution in the development
conversation; its original author, source and SPDX licence have not been supplied. It is
therefore not copied into the packaged texture assets or committed as a redistributable
project asset. The native renderer loads it locally with file-size, image-size and allocation
limits and preserves the image colours and alpha. For a browser deployment the owner may separately provide the image as `assets/user/milky_way.png` on the same origin; it is not packaged automatically.
