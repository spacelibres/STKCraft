> **Last reviewed:** 2026-12-22 · **Last updated:** 2026-12-22 · **Change:** minor · **Target:** V0.1.0

# External resources

Celestial textures are files separate from the executable. On native platforms, `STKCRAFT_ASSETS_DIR`, if set at runtime, selects its `textures/` subdirectory. Otherwise the application searches `assets/textures/` beside the executable, the macOS application resources directory, or `crates/render/assets/textures/` in a development checkout. An invalid explicitly configured directory is reported rather than silently replaced. Resources are not downloaded automatically.

The Windows and Linux local packaging scripts stage textures and `ATTRIBUTION.md` separately from the executable. Keep `assets/textures/` beside the program. Names are restricted to the project catalogue; each image is limited to 16 MiB and 4096×4096 pixels. Missing or invalid resources are reported. Bodies without a trusted surface texture or attitude model use a plain sphere and an unavailable-resource or attitude notice; an unoriented surface image and graticule are not drawn.

The desktop reads `icons/*.svg` from the resource root. Deploy the full set and notices when updating an installation or `STKCRAFT_ASSETS_DIR`. Each drawing has a 16 KiB limit and a flat shape allowlist. The renderer caches a mask by artwork, logical size and current pixel density. Missing or invalid button assets fall back to a short caption. The standalone Rust browser timeline embeds the same SVG sources at build time. The native window and welcome screen retain the separate project mark `brand/albatross.png`.

Authorized owners can supply the original `brand/icon-white.svg` and `brand/icon-navy.svg` under the same desktop asset root. The menu checks the SHA-256 digests in [ATTRIBUTION.md](../../ATTRIBUTION.md). Unavailable or mismatched marks are omitted. These external files are excluded from distribution.

Browser deployments fetch textures asynchronously from the same-origin `assets/textures/`. The owner's galaxy image is read from `user/milky_way.png` under the resource root, for example `assets/user/milky_way.png` in a checkout or beside the program; browser deployments use the same-origin `assets/user/milky_way.png`. Its original source and SPDX licence remain unconfirmed, so the project does not automatically package or redistribute it. Browser runtime loading still needs verification.

On native platforms, set `CRAFT_FONTS_DIR` at runtime to the craft-fonts checkout root to load fonts externally from its manifest. The system font stack remains the fallback if it is unset or loading fails. This directory is not a build or package input. Web does not yet load external craft-fonts; the UI framework retains basic embedded fonts. See [typography and style](typography-and-style.md).

## Revision history

- 2026-11-09: Defined external resource paths and limits.

Language catalogues load externally from `assets/i18n/<language>.tsv`: native applications use `STKCRAFT_ASSETS_DIR` or the installed asset directory, development builds may use the checkout, and Web fetches from the same origin. Files are limited to 1 MiB and must be UTF-8 with valid, unique keys. Missing or damaged files are reported and English source keys are shown; changes are read after restart. English source keys remain in code until migration to symbolic keys.

NAIF ephemerides load from an external kernel directory and are not embedded in the executable. Local DE440s, SAT441, JUP365 and MAR099 were checked against NASA [planetary](https://naif.jpl.nasa.gov/pub/naif/generic_kernels/spk/planets/aa_checksums.txt) and [satellite](https://naif.jpl.nasa.gov/pub/naif/generic_kernels/spk/satellites/aa_checksums.txt) MD5 lists, with SHA-256 also calculated; coverage, kernel-type support and automatic management require further verification.

Verification record (2026-11-09; local file hashes, MD5 matches the NASA lists)：

| File | NASA MD5 | Local SHA-256 |
|---|---|---|
| `de440s.bsp` | `3917ee56769db332790c751e2168843d` | `c1c7feeab882263fc493a9d5a5b2ddd71b54826cdf65d8d17a76126b260a49f2` |
| `sat441.bsp` | `0d081d7e58504450cf2aa0b151a36b41` | `d7e444a9ba7a52b8f448ff0747030789524d2f0c1212e4e2bd7f5fc3c96444d5` |
| `jup365.bsp` | `9dcee11a333945310db8b76eb695fc9c` | `dbf016c01ba4d022154838000cf3f06962cf958ddc503a366f7fe8f81495c5cb` |
| `mar099.bsp` | `46f5740f86ec78b978ab96a82f0e42b7` | `9991e57b196bae1a096acc6e2afc6718102ee420d684695de0f0333064c046bc` |

Run `pwsh -File packaging/get-naif-kernels.ps1 -Kernel de440s.bsp` to download a missing file on demand. The script allows five fixed NASA addresses, bounds transferred bytes and verifies pinned SHA-256. Existing files are verified and never overwritten; `-VerifyOnly` performs no download. The native UI reads the external `assets/naif/kernels.tsv` catalog and verifies and loads files in the background as focus changes. Specify the data directory with `--kernels <directory>` or `STKCRAFT_KERNEL_DIR`; otherwise the app searches `kernels/naif` in the working directory and program ancestors. It does not download automatically. Managed files are ordered by path; manually loaded kernels take precedence. Missing files and hash mismatches are reported without inventing data. The catalog covers the four SPKs above and one time kernel.

The 3D WGSL shader is the external `assets/shaders/universe.wgsl`, resolved from the same native asset root or Web same-origin path as language catalogues. Missing, oversized or invalid shader data is reported by the renderer. Neither kernels nor shader files are embedded binary resources.

On 2026-11-09, the local `kernels/naif/gm_de440.tpc` SHA-256 `924ddf4fb9ead9fe8a1aa55780bcabde40b09d00065d58226e24b68d8092f140` matched the file retrieved from [NAIF's gm_de440.tpc](https://naif.jpl.nasa.gov/pub/naif/generic_kernels/pck/gm_de440.tpc). Its entries have different origins; not every value should be described as a DE440 measurement. Binding a host GM requires the corresponding NAIF ID, file path and expected SHA-256. A matching hash verifies content, not publisher identity by itself.

The CLI accepts repeated `kernel --load` arguments in order as `spk:<SHA-256>:<path>`, `text:<SHA-256>:<path>` or `file:<path>`; SPKs and LSKs require the first and second forms respectively and content type is checked from the header. Meta-kernels are read as manifests only; their children must be specified and loaded separately. CLI and graphical sessions are independent. The GUI accepts a path and expected SHA-256 for background verification and commit, and requests a retry if the kernel set changes in the meantime. The result shows the path and digest supplied in that request; the path may change later. Managed catalog kernels still load in the background as needed.

On 2026-11-10, the file retrieved from [NAIF naif0012.tls](https://naif.jpl.nasa.gov/pub/naif/generic_kernels/lsk/naif0012.tls) matched the local SHA-256 `678e32bdb5a744117a467cd9601cd6b373f0e9bc9bbde1371d5eee39600a039b`. It is loaded externally, with digest, complete parameters and leap-policy checks; SPK time conversion is unavailable if the file is missing or inconsistent. A digest checks file identity, not publisher identity by itself. The user can download it explicitly with `packaging/get-naif-kernels.ps1`; the application does not download automatically.

## Managed directories and Rust API

The host supplies a trusted `assets/naif/kernels.tsv` and a read-only data directory. The manifest accepts up to 64 KiB and 128 entries. Each tab-separated row names a group, a single filename and a SHA-256 digest. Exactly one time model and at least one planetary base SPK are required. Earth and Moon use the base set. Titan also selects the Saturn group. Check actual coverage by target and epoch. With `STKCRAFT_ASSETS_DIR` set, only that root is searched for the manifest. A supplied digest alone cannot authenticate a publisher.

Native Rust clients can call `stkcraft_engine::managed::load_focused_kernels(&mut engine, root, "earth")`. Interactive hosts can open a `KernelDirectory` outside the lock, take the lock briefly for `request`, run `FocusLoad::verify` outside it and reacquire it for `VerifiedFocus::install`. Alternatively, poll a `FocusLoader`. It runs one worker at a time and discards superseded results. Escaped paths, duplicates, conflicting hashes or types, an inconsistent time model, insufficient capacity or a stale session or revision prevent all additions in the batch. File metadata only triggers retries.

Verified sources persist in the current engine. A focus or directory change neither unloads existing kernels nor automatically refreshes their content. Use a fresh engine for isolation. The [CLI](cli.md) selects a directory and focus explicitly at startup. WASM can parse a supplied manifest. Directory access and background loading are native only.
