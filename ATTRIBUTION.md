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
- the 2D map graticule and coastlines derived from public-domain Natural Earth data (to be
  recorded here when the first coastline file is committed).

| Asset | Author | Source | Licence | Notes |
|---|---|---|---|---|
| `assets/user/fonts/Inter-Regular.ttf` (optional local resource) | The Inter Project Authors | https://github.com/storytold/craft-fonts/tree/aced4137c022f1f587624d48e81ec77e1914a9cc/fonts/inter | OFL-1.1 | External runtime font; licence copied beside font. |
| `assets/user/fonts/NanumGothic-Regular.ttf` (optional local resource) | NHN Corporation | https://github.com/storytold/craft-fonts/tree/aced4137c022f1f587624d48e81ec77e1914a9cc/fonts/nanum-gothic | OFL-1.1 | External Korean font; licence copied beside font. |

| `assets/icons/circle-check.svg` and `assets/icons/circle-check.png` | Lucide contributors | https://registry.npmjs.org/lucide-static/-/lucide-static-1.49.0.tgz#icons/circle-check.svg | ISC AND MIT | SVG from lucide-static 1.49.0; 64 px PNG derived from original geometry. |
| `assets/icons/circle-help.svg` and `assets/icons/circle-help.png` | Lucide contributors | https://registry.npmjs.org/lucide-static/-/lucide-static-1.49.0.tgz#icons/circle-help.svg | ISC AND MIT | SVG from lucide-static 1.49.0; 64 px PNG derived from original geometry. |
| `assets/icons/clock.svg` and `assets/icons/clock.png` | Lucide contributors | https://registry.npmjs.org/lucide-static/-/lucide-static-1.49.0.tgz#icons/clock.svg | ISC AND MIT | SVG from lucide-static 1.49.0; 64 px PNG derived from original geometry. |
| `assets/icons/crosshair.svg` and `assets/icons/crosshair.png` | Lucide contributors | https://registry.npmjs.org/lucide-static/-/lucide-static-1.49.0.tgz#icons/crosshair.svg | ISC AND MIT | SVG from lucide-static 1.49.0; 64 px PNG derived from original geometry. |
| `assets/icons/download.svg` and `assets/icons/download.png` | Lucide contributors | https://registry.npmjs.org/lucide-static/-/lucide-static-1.49.0.tgz#icons/download.svg | ISC AND MIT | SVG from lucide-static 1.49.0; 64 px PNG derived from original geometry. |
| `assets/icons/eye.svg` and `assets/icons/eye.png` | Lucide contributors | https://registry.npmjs.org/lucide-static/-/lucide-static-1.49.0.tgz#icons/eye.svg | ISC AND MIT | SVG from lucide-static 1.49.0; 64 px PNG derived from original geometry. |
| `assets/icons/eye-off.svg` and `assets/icons/eye-off.png` | Lucide contributors | https://registry.npmjs.org/lucide-static/-/lucide-static-1.49.0.tgz#icons/eye-off.svg | ISC AND MIT | SVG from lucide-static 1.49.0; 64 px PNG derived from original geometry. |
| `assets/icons/file-plus.svg` and `assets/icons/file-plus.png` | Lucide contributors | https://registry.npmjs.org/lucide-static/-/lucide-static-1.49.0.tgz#icons/file-plus.svg | ISC AND MIT | SVG from lucide-static 1.49.0; 64 px PNG derived from original geometry. |
| `assets/icons/folder-open.svg` and `assets/icons/folder-open.png` | Lucide contributors | https://registry.npmjs.org/lucide-static/-/lucide-static-1.49.0.tgz#icons/folder-open.svg | ISC AND MIT | SVG from lucide-static 1.49.0; 64 px PNG derived from original geometry. |
| `assets/icons/house.svg` and `assets/icons/house.png` | Lucide contributors | https://registry.npmjs.org/lucide-static/-/lucide-static-1.49.0.tgz#icons/house.svg | ISC AND MIT | SVG from lucide-static 1.49.0; 64 px PNG derived from original geometry. |
| `assets/icons/maximize-2.svg` and `assets/icons/maximize-2.png` | Lucide contributors | https://registry.npmjs.org/lucide-static/-/lucide-static-1.49.0.tgz#icons/maximize-2.svg | ISC AND MIT | SVG from lucide-static 1.49.0; 64 px PNG derived from original geometry. |
| `assets/icons/moon.svg` and `assets/icons/moon.png` | Lucide contributors | https://registry.npmjs.org/lucide-static/-/lucide-static-1.49.0.tgz#icons/moon.svg | ISC AND MIT | SVG from lucide-static 1.49.0; 64 px PNG derived from original geometry. |
| `assets/icons/orbit.svg` and `assets/icons/orbit.png` | Lucide contributors | https://registry.npmjs.org/lucide-static/-/lucide-static-1.49.0.tgz#icons/orbit.svg | ISC AND MIT | SVG from lucide-static 1.49.0; 64 px PNG derived from original geometry. |
| `assets/icons/palette.svg` and `assets/icons/palette.png` | Lucide contributors | https://registry.npmjs.org/lucide-static/-/lucide-static-1.49.0.tgz#icons/palette.svg | ISC AND MIT | SVG from lucide-static 1.49.0; 64 px PNG derived from original geometry. |
| `assets/icons/pause.svg` and `assets/icons/pause.png` | Lucide contributors | https://registry.npmjs.org/lucide-static/-/lucide-static-1.49.0.tgz#icons/pause.svg | ISC AND MIT | SVG from lucide-static 1.49.0; 64 px PNG derived from original geometry. |
| `assets/icons/play.svg` and `assets/icons/play.png` | Lucide contributors | https://registry.npmjs.org/lucide-static/-/lucide-static-1.49.0.tgz#icons/play.svg | ISC AND MIT | SVG from lucide-static 1.49.0; 64 px PNG derived from original geometry. |
| `assets/icons/plus.svg` and `assets/icons/plus.png` | Lucide contributors | https://registry.npmjs.org/lucide-static/-/lucide-static-1.49.0.tgz#icons/plus.svg | ISC AND MIT | SVG from lucide-static 1.49.0; 64 px PNG derived from original geometry. |
| `assets/icons/radar.svg` and `assets/icons/radar.png` | Lucide contributors | https://registry.npmjs.org/lucide-static/-/lucide-static-1.49.0.tgz#icons/radar.svg | ISC AND MIT | SVG from lucide-static 1.49.0; 64 px PNG derived from original geometry. |
| `assets/icons/redo-2.svg` and `assets/icons/redo-2.png` | Lucide contributors | https://registry.npmjs.org/lucide-static/-/lucide-static-1.49.0.tgz#icons/redo-2.svg | ISC AND MIT | SVG from lucide-static 1.49.0; 64 px PNG derived from original geometry. |
| `assets/icons/satellite.svg` and `assets/icons/satellite.png` | Lucide contributors | https://registry.npmjs.org/lucide-static/-/lucide-static-1.49.0.tgz#icons/satellite.svg | ISC AND MIT | SVG from lucide-static 1.49.0; 64 px PNG derived from original geometry. |
| `assets/icons/save.svg` and `assets/icons/save.png` | Lucide contributors | https://registry.npmjs.org/lucide-static/-/lucide-static-1.49.0.tgz#icons/save.svg | ISC AND MIT | SVG from lucide-static 1.49.0; 64 px PNG derived from original geometry. |
| `assets/icons/search.svg` and `assets/icons/search.png` | Lucide contributors | https://registry.npmjs.org/lucide-static/-/lucide-static-1.49.0.tgz#icons/search.svg | ISC AND MIT | SVG from lucide-static 1.49.0; 64 px PNG derived from original geometry. |
| `assets/icons/settings.svg` and `assets/icons/settings.png` | Lucide contributors | https://registry.npmjs.org/lucide-static/-/lucide-static-1.49.0.tgz#icons/settings.svg | ISC AND MIT | SVG from lucide-static 1.49.0; 64 px PNG derived from original geometry. |
| `assets/icons/sparkles.svg` and `assets/icons/sparkles.png` | Lucide contributors | https://registry.npmjs.org/lucide-static/-/lucide-static-1.49.0.tgz#icons/sparkles.svg | ISC AND MIT | SVG from lucide-static 1.49.0; 64 px PNG derived from original geometry. |
| `assets/icons/sun.svg` and `assets/icons/sun.png` | Lucide contributors | https://registry.npmjs.org/lucide-static/-/lucide-static-1.49.0.tgz#icons/sun.svg | ISC AND MIT | SVG from lucide-static 1.49.0; 64 px PNG derived from original geometry. |
| `assets/icons/triangle-alert.svg` and `assets/icons/triangle-alert.png` | Lucide contributors | https://registry.npmjs.org/lucide-static/-/lucide-static-1.49.0.tgz#icons/triangle-alert.svg | ISC AND MIT | SVG from lucide-static 1.49.0; 64 px PNG derived from original geometry. |
| `assets/icons/undo-2.svg` and `assets/icons/undo-2.png` | Lucide contributors | https://registry.npmjs.org/lucide-static/-/lucide-static-1.49.0.tgz#icons/undo-2.svg | ISC AND MIT | SVG from lucide-static 1.49.0; 64 px PNG derived from original geometry. |
| `assets/icons/zoom-in.svg` and `assets/icons/zoom-in.png` | Lucide contributors | https://registry.npmjs.org/lucide-static/-/lucide-static-1.49.0.tgz#icons/zoom-in.svg | ISC AND MIT | SVG from lucide-static 1.49.0; 64 px PNG derived from original geometry. |
| `assets/icons/zoom-out.svg` and `assets/icons/zoom-out.png` | Lucide contributors | https://registry.npmjs.org/lucide-static/-/lucide-static-1.49.0.tgz#icons/zoom-out.svg | ISC AND MIT | SVG from lucide-static 1.49.0; 64 px PNG derived from original geometry. |
| `assets/icons/LICENSE-lucide.txt` | Lucide contributors | https://registry.npmjs.org/lucide-static/-/lucide-static-1.49.0.tgz | ISC AND MIT | Original package licence, including MIT notice for Feather-derived icons. |
| `assets/brand/albatross.png` | ArtCraft Team / STKCraft contributors | https://github.com/spacelibres/STKCraft_web/blob/main/public/brand/albatross.png | MIT | Project albatross mark; brand use only. |
| `assets/brand/stkcraft.ico` | ArtCraft Team / STKCraft contributors | Derived from `assets/brand/albatross.png` | MIT | Windows executable icon and shell metadata; derived from the project mark. |
| `crates/render/assets/textures/saturn-ring.png` | Solar System Scope | https://commons.wikimedia.org/wiki/File:Solarsystemscope_texture_8k_saturn_ring_alpha.png | CC-BY-4.0 | NASA-imagery-based radial texture; original SHA-1 9b1bb78abcebc4b30fc4436cf44b71a09641f399, resized from 8192x500 to 4096x250. Radial mapping is illustrative. |
| `crates/render/assets/textures/{sun,mercury,venus,earth,mars,jupiter,saturn,uranus,neptune,moon,milkyway}.jpg` | Solar System Scope | https://www.solarsystemscope.com/textures/ | CC-BY-4.0 | Public planet maps derived from NASA imagery; downscaled to 1024x512 (milkyway 2048x1024) with Pillow. |

## Standards documents, kernels and reference data

These are not shipped assets, but they need a licence note all the same.

| Item | Author | Source | Licence / terms | Notes |
|---|---|---|---|---|
| CCSDS standards corpus (496 PDFs, local only) | CCSDS | https://ccsds.org/ | CCSDS publication terms; development reference only | Stored under `docs/ccsds_standards/`, git-ignored, never redistributed with the app. Index and SHA-256 in `docs/ccsds-standards.md` / `docs/ccsds-standards.sha256`. |
| NAIF/SPICE kernels (optional download) | NASA/JPL NAIF | https://naif.jpl.nasa.gov/ | NAIF rules: unmodified kernels may be redistributed with attribution | Not committed; downloaded with a pinned SHA-256 and the original attribution preserved. |
| nyx-space, ANISE, hifitime (reference only) | Nyx Space | https://github.com/nyx-space | AGPL-3.0 / MPL-2.0 | Not dependencies, not linked, not vendored; see `docs/adr/0002-ccsds-first-and-spice-kernels.md`. |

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
