# Managing build storage

> **Last reviewed:** 2026-11-09 · **Last updated:** 2026-11-09 · **Change:** major · **Status:** implemented; platform size measurements are local, not release guarantees

Rust's `target` includes dependencies, test executables, incremental caches and debug symbols; it is not the size of the final application. Development and test profiles disable incremental compilation and debug symbols by default to limit long-term disk use. Rebuilds may be slower and stack traces less informative. Release builds retain Cargo's default optimization: a local comparison produced smaller binaries with size optimization but noticeably slowed one orbit-computation sample. Panic unwinding remains enabled for session crash recovery; do not switch to abort merely to reduce size.

## Local Windows executable

Run `pwsh -File packaging/build-local-windows.ps1`. The script reads the workspace version, writes `dist/local/stkcraft-<version>/stkcraft-<version>.exe` with separate resources, and checks the reported version. After validation it removes only older executables managed by this workflow and cleans the Cargo release cache; it preserves user resources in older folders. It reports an error if an old executable is running or cleanup fails. Unset a different `CARGO_TARGET_DIR` first. Cargo still names its transient intermediate output; that is not the delivered executable.

## Enable debugging when needed

Enable debug information for the command being investigated, then return to the default. PowerShell:

```powershell
$env:CARGO_PROFILE_DEV_DEBUG = '1'
cargo build -p stkcraft
Remove-Item Env:CARGO_PROFILE_DEV_DEBUG
```

macOS, Linux or FreeBSD shell:

```sh
CARGO_PROFILE_DEV_DEBUG=1 cargo build -p stkcraft
```

Use `CARGO_PROFILE_TEST_DEBUG=1` for tests. If incremental compilation is needed, set `CARGO_INCREMENTAL=1` for that command; it overrides the profile and increases cache use. See [Cargo environment variables](https://doc.rust-lang.org/cargo/reference/environment-variables.html).

## Clean build caches

First ensure no build is running and back up build outputs you need to retain. `cargo clean` deletes executables and other artifacts in the selected directory; the next build must recreate them. Do not store user projects, kernels or sole copies in `target`.

```sh
cargo clean --profile dev --dry-run
cargo clean --profile dev
cargo clean --release --dry-run
cargo clean --release
```

For an isolated temporary target directory, inspect with `cargo clean --target-dir <directory> --dry-run` before cleaning. Confirm it is a disposable Cargo target directory; never point this option at the project root or a user data directory. The local Windows build script cleans its release cache after validation; clean other builds as needed. Measure binary size, build time and runtime performance separately on each platform; the profile does not guarantee them.

## Revision history

| Date | Change | Summary |
|---|---|---|
| 2026-11-09 | major | Document space-conscious profiles, opt-in debugging and Cargo cleanup |
