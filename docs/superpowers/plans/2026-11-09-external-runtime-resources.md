# External runtime resources implementation plan

**Objective:** Keep language catalogues and NAIF scientific data external to the executable, preserving native and Web operation, provenance and bounded loading.

1. [x] Replace compiled language catalogue bytes with bounded runtime reads from `assets/i18n/`; use the explicit asset root first, then installed/development roots. Missing or malformed catalogues must be reported; no hidden embedded translations. Retain source keys as an emergency readable fallback until symbolic UI keys are migrated.
2. [x] On Web, fetch language files from the same origin asynchronously, bound response size, trigger a repaint, and report unavailable resources without breaking WASM.
3. [x] Stage language and WGSL shader files in native packaging; verify independent resources, custom resource roots, missing files, malformed input and Web compilation.
4. [ ] Audit NAIF kernel loading, external resource locations, SHA-256 provenance and coverage. Provide a user-directed NASA data acquisition path with verified hashes; avoid duplicating or silently deleting user-owned kernels, and do not claim unavailable kernel types are implemented.
5. [ ] Update bilingual documentation, version/changelog, full CI, visual verification and a versioned local executable. Track remaining embedded data and explicit limitations honestly.

The first four SPKs were matched against NASA published MD5 and locally pinned SHA-256; the download script has been tested against existing and corrupt local files. Direct NASA download and Web browser execution remain unverified in this environment. Kernel selection now includes the planetary base alongside a requested subsystem.
