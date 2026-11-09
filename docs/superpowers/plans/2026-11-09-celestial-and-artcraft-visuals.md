# Celestial rendering and ArtCraft resources

**Goal:** Address the five owner requests using one world/camera pipeline and external resources, while preserving source and licence information.

1. [x] Draw Saturn's physical ring plane in 3D, aligned to its body attitude and depth-tested with Saturn; verify dimensions and near/far occlusion in geometry and a native screenshot.
2. [x] Color major-planet orbit previews using each body's established color, retaining source/availability semantics and testing distinct planetary paths.
3. [x] Move the owner's galaxy image to `assets/user/milky_way.png`, keep it ignored by Git, use the same external resource root on native and web, verify its checksum and loading, and never auto-redistribute it.
4. [ ] Identify the actual ArtCraft suite's UI icon files and their licence, use those assets externally with a bounded runtime loader, and remove the replacement hand-drawn glyphs.
5. [ ] Use the supplied ArtCraft albatross as the application/window/welcome/About logo from the packaged external brand resource; verify executable-relative loading and actual screen output.
6. [ ] Complete focused tests and full gates including WASM, inspect native screenshots, update documentation/version/changelog for each validated increment, commit, and clean dedicated Cargo outputs.
