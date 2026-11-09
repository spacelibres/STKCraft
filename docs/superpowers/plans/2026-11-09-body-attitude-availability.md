# Explicit body attitude availability

**Goal:** Close the P1 state/host gap where missing body orientation silently becomes an identity rotation in 3D, making a body-fixed view and sensor geometry look valid.

**Contract:** Carry the presence of a rotation explicitly in `WorldBody`. A known spherical body may still be drawn as a featureless marker without a rotation, but its surface image and grid must not imply a known orientation. Body-fixed camera and fixed-boresight sensor geometry must report unavailable when the relevant body rotation is absent; tracking geometry uses resolved positions. Keep Earth EOP and existing frame transforms unchanged.

1. [x] Reproduce unsupported natural-satellite and structural-node body-fixed views silently using identity; reproduce the false oriented surface image.
2. [x] Replace implicit identity fallback with optional orientation; handle unavailable orientation explicitly in the camera, mesh, grid, intersection and sensor paths.
3. [x] Verify Earth and supported planetary frame behavior, natural-satellite fallback, tracking/fixed sensors, map and native/WASM gates. Inspect a rendered image, update bilingual changelog and version, review and commit.
