# External resource migration plan

**Goal:** Keep large visual resources outside the executable while preserving a single, explicit resource contract for native and web builds.

**Constraints:** No embedded image or optional font files; keep assets and licensing notices, bound file size and decoded image allocation, reject traversal, report unavailable resources, and do not fetch arbitrary third-party URLs. Preserve the user's local `milky_way.png` and do not bundle it without a redistributable licence. Native packages must carry attributed resource files separately from executables; web resources must be served separately, with an explicit loading/error state. No invented visual data or compatibility-only state path.

1. [x] Replace compiled-in celestial textures with a bounded external resource loader and test normal, missing, malformed, oversized and traversal inputs.
2. [ ] Integrate the same source into GPU and 2D map rendering; verify native rendering and the web loading path without embedding texture bytes.
3. [x] Replace optional build-time font embedding with bounded runtime font discovery, retaining the system-font fallback and visible diagnostics.
4. [x] Stage attributed external assets in native packages and document resource locations, installation and offline behavior in both languages.
5. [ ] Measure clean executable and resource sizes, run `cargo xtask ci` including WASM, update both changelogs, and commit each verified increment.

The old software 3D rendering code remains scheduled for removal after 2D migration. It is not a reason to retain embedded resources or add compatibility code.

Status: native loading, package and size measurements passed; the WASM target compiles, but a real browser fetch test is still outstanding. The local quality gate passed before the final changelog and packaging metadata updates; rerun it before committing.
