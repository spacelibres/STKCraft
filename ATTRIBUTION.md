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
optional build input. The STKCraft wordmark and app icon are original project marks; they are
licensed with the project under MIT OR Apache-2.0 unless a `LICENSE-brand.txt` says otherwise.

Generated-in-code assets are original and have no file to list:
- the UI icon set (`crates/ui-egui/src/icons.rs`);
- the procedural Earth and star field (`crates/render/src/globe.rs`, `stars.rs`);
- the sample scenario (`crates/engine/src/sample.rs`);
- the 2D map graticule and coastlines derived from public-domain Natural Earth data (to be
  recorded here when the first coastline file is committed).

| Asset | Author | Source | Licence | Notes |
|---|---|---|---|---|
| _(none yet — V0.1.0 design stage)_ | | | | |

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
