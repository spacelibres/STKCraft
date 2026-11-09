> **Last reviewed:** 2026-11-09 · **Last updated:** 2026-11-09 · **Change:** major · **Target:** V0.1.0

# External resources

Celestial textures are files separate from the executable. On native platforms, `STKCRAFT_ASSETS_DIR`, if set at runtime, selects its `textures/` subdirectory. Otherwise the application searches `assets/textures/` beside the executable, the macOS application resources directory, or `crates/render/assets/textures/` in a development checkout. An invalid explicitly configured directory is reported rather than silently replaced. Resources are not downloaded automatically.

The Windows and Linux local packaging scripts stage textures and `ATTRIBUTION.md` separately from the executable. Keep `assets/textures/` beside the program. Names are restricted to the project catalogue; each image is limited to 16 MiB and 4096×4096 pixels. Missing or invalid resources are reported. Bodies without a trusted surface texture or attitude model use a plain sphere and an unavailable-resource or attitude notice; an unoriented surface image and graticule are not drawn. Some existing moon textures are procedurally generated illustrations rather than observed surface data; see `ATTRIBUTION.md` for provenance.

Browser deployments fetch textures asynchronously from the same-origin `assets/textures/`. Deployers may provide the owner's galaxy image separately at same-origin `assets/milky_way.png`; the native application reads a user-supplied `milky_way.png` from the project root or beside the executable. Its original source and SPDX licence remain unconfirmed, so the project does not automatically package or redistribute it. Browser runtime loading still needs verification.

On native platforms, set `CRAFT_FONTS_DIR` at runtime to the craft-fonts checkout root to load fonts externally from its manifest. The system font stack remains the fallback if it is unset or loading fails. This directory is not a build or package input. Web does not yet load external craft-fonts; the UI framework retains basic embedded fonts. See [typography and style](typography-and-style.md).

## Revision history

- 2026-11-09: Defined external resource paths and limits.
