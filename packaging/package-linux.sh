#!/usr/bin/env bash
# Build the unsigned Linux tar.gz for STKCraft.
#
# Builds stkcraft and stkcraft-cli, stages LICENSE-APACHE, LICENSE-MIT, NOTICE,
# README.md and BUILD-INFO.txt, then writes a .tar.gz under dist/release.
# No code signing, no upload, no git mutation and no CI secrets. Exits non-zero
# on any missing input or failed command.
#
# Usage:
#   bash packaging/package-linux.sh [--dry-run] [--output-dir DIR] [--target TRIPLE] [--no-build]
#
# --dry-run     validate inputs and print the planned package; no build, no writes
# --output-dir  output directory relative to the repository root (default: dist/release)
# --target      optional Rust target triple (binaries are read from target/<triple>/release)
# --no-build    reuse already-built release binaries
set -euo pipefail

REPO_ROOT=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
OUTPUT_DIR="dist/release"
TARGET=""
NO_BUILD=0
DRY_RUN=0

usage() {
    sed -n '2,14p' "$0" | sed 's/^# \{0,1\}//'
}

fail() {
    echo "packaging-linux: $*" >&2
    exit 1
}

while [[ $# -gt 0 ]]; do
    case "$1" in
        --dry-run) DRY_RUN=1 ;;
        --output-dir)
            [[ $# -ge 2 ]] || fail "--output-dir needs a value"
            OUTPUT_DIR="$2"
            shift
            ;;
        --target)
            [[ $# -ge 2 ]] || fail "--target needs a value"
            TARGET="$2"
            shift
            ;;
        --no-build) NO_BUILD=1 ;;
        -h|--help) usage; exit 0 ;;
        *) fail "unknown option: $1" ;;
    esac
    shift
done

[[ -f "$REPO_ROOT/Cargo.toml" ]] || fail "Cargo.toml not found under $REPO_ROOT"
for name in LICENSE-APACHE LICENSE-MIT NOTICE README.md ATTRIBUTION.md; do
    [[ -f "$REPO_ROOT/$name" ]] || fail "missing repository file: $name"
done
[[ -d "$REPO_ROOT/crates/render/assets/textures" ]] || fail "missing external texture directory"
[[ -d "$REPO_ROOT/assets/i18n" ]] || fail "missing external language catalogues"
[[ -f "$REPO_ROOT/assets/shaders/universe.wgsl" ]] || fail "missing universe shader resource"
for code in en zh de es fr ja ko ru; do
    [[ -f "$REPO_ROOT/assets/i18n/$code.tsv" ]] || fail "missing language catalogue: $code"
done

VERSION=$(awk '
    /^\[workspace.package\]/ { in_pkg = 1; next }
    /^\[/ { in_pkg = 0 }
    in_pkg && /^[[:space:]]*version[[:space:]]*=/ {
        line = $0
        sub(/^[^=]*=[[:space:]]*/, "", line)
        gsub(/["[:space:]]/, "", line)
        print line
        exit
    }
' "$REPO_ROOT/Cargo.toml")
[[ -n "$VERSION" ]] || fail "workspace version not found in Cargo.toml"

MACHINE=$(uname -m 2>/dev/null || echo unknown)
case "$MACHINE" in
    x86_64|amd64) ARCH=x86_64 ;;
    aarch64|arm64) ARCH=aarch64 ;;
    *) if [[ $DRY_RUN -eq 1 ]]; then ARCH="unknown-$MACHINE"; else fail "unsupported machine: $MACHINE"; fi ;;
esac

BUILD_SHA=${STKCRAFT_BUILD_SHA:-}
if [[ -z "$BUILD_SHA" ]] && command -v git >/dev/null 2>&1; then
    BUILD_SHA=$(git -C "$REPO_ROOT" rev-parse --short=12 HEAD 2>/dev/null || true)
fi
BUILD_SHA=${BUILD_SHA:-unknown}
BUILD_DATE=${STKCRAFT_BUILD_DATE:-$(date -u +%Y-%m-%dT%H:%M:%SZ)}

case "$OUTPUT_DIR" in
    /*) ;;
    *) OUTPUT_DIR="$REPO_ROOT/$OUTPUT_DIR" ;;
esac
if [[ -n "$TARGET" ]]; then
    RELEASE_DIR="$REPO_ROOT/target/$TARGET/release"
else
    RELEASE_DIR="$REPO_ROOT/target/release"
fi
PACKAGE_NAME="stkcraft-$VERSION-linux-$ARCH"
STAGE_DIR="$OUTPUT_DIR/$PACKAGE_NAME"
TARBALL="$OUTPUT_DIR/$PACKAGE_NAME.tar.gz"

echo "stkcraft package: $PACKAGE_NAME"
echo "  repo:    $REPO_ROOT"
echo "  output:  $OUTPUT_DIR"
echo "  version: $VERSION"
echo "  commit:  $BUILD_SHA"
echo "  date:    $BUILD_DATE"
echo "  dry-run: $DRY_RUN"

if [[ $DRY_RUN -eq 1 ]]; then
    BUILD_PLAN="cargo build --release -p stkcraft -p stkcraft-cli"
    if [[ -n "$TARGET" ]]; then
        BUILD_PLAN="$BUILD_PLAN --target $TARGET"
    fi
    echo "would build: $BUILD_PLAN"
    echo "would read:  $RELEASE_DIR/stkcraft"
    echo "would read:  $RELEASE_DIR/stkcraft-cli"
    echo "would stage external textures: $REPO_ROOT/crates/render/assets/textures"
    echo "would stage: $STAGE_DIR"
    echo "would write: $TARBALL"
    echo "dry run: no files were built or written"
    exit 0
fi

[[ $(uname -s) == Linux ]] || fail "the Linux package must be built on Linux (use --dry-run elsewhere)"

if [[ $NO_BUILD -eq 0 ]]; then
    command -v cargo >/dev/null 2>&1 || fail "cargo was not found on PATH; install the Rust toolchain or pass --no-build"
    echo "building release binaries..."
    export STKCRAFT_BUILD_SHA="$BUILD_SHA"
    export STKCRAFT_BUILD_DATE="$BUILD_DATE"
    BUILD_ARGS=(build --release -p stkcraft -p stkcraft-cli)
    if [[ -n "$TARGET" ]]; then
        BUILD_ARGS+=(--target "$TARGET")
    fi
    (cd "$REPO_ROOT" && cargo "${BUILD_ARGS[@]}") || fail "cargo build failed"
else
    echo "note: --no-build reuses binaries that may not embed the recorded commit"
fi

[[ -f "$RELEASE_DIR/stkcraft" ]] || fail "missing binary: $RELEASE_DIR/stkcraft"
[[ -f "$RELEASE_DIR/stkcraft-cli" ]] || fail "missing binary: $RELEASE_DIR/stkcraft-cli"
command -v tar >/dev/null 2>&1 || fail "tar was not found on PATH"

mkdir -p "$OUTPUT_DIR"
rm -rf "$STAGE_DIR"
rm -f "$TARBALL"
mkdir -p "$STAGE_DIR"

cp "$RELEASE_DIR/stkcraft" "$STAGE_DIR/stkcraft"
cp "$RELEASE_DIR/stkcraft-cli" "$STAGE_DIR/stkcraft-cli"
chmod 755 "$STAGE_DIR/stkcraft" "$STAGE_DIR/stkcraft-cli"
for name in LICENSE-APACHE LICENSE-MIT NOTICE README.md ATTRIBUTION.md; do
    cp "$REPO_ROOT/$name" "$STAGE_DIR/$name"
done
[[ -f "$REPO_ROOT/assets/brand/albatross.png" && -f "$REPO_ROOT/assets/icons/LICENSE-lucide.txt" ]] || fail "missing interface resources"
mkdir -p "$STAGE_DIR/assets/brand" "$STAGE_DIR/assets/icons"
cp "$REPO_ROOT/assets/brand/albatross.png" "$STAGE_DIR/assets/brand/"
cp "$REPO_ROOT"/assets/icons/* "$STAGE_DIR/assets/icons/"
mkdir -p "$STAGE_DIR/assets/textures"
cp "$REPO_ROOT"/crates/render/assets/textures/*.jpg "$REPO_ROOT"/crates/render/assets/textures/*.png "$STAGE_DIR/assets/textures/"
mkdir -p "$STAGE_DIR/assets/i18n"
cp "$REPO_ROOT"/assets/i18n/*.tsv "$STAGE_DIR/assets/i18n/"
mkdir -p "$STAGE_DIR/assets/shaders"
cp "$REPO_ROOT/assets/shaders/universe.wgsl" "$STAGE_DIR/assets/shaders/"

cat > "$STAGE_DIR/BUILD-INFO.txt" <<EOF
STKCraft $VERSION
platform: linux-$ARCH
commit: $BUILD_SHA
build date: $BUILD_DATE
signing: unsigned
EOF

echo "smoke test: stkcraft-cli --version"
CLI_VERSION=$("$STAGE_DIR/stkcraft-cli" --version) || fail "stkcraft-cli --version failed"
echo "  $CLI_VERSION"

tar -C "$OUTPUT_DIR" -czf "$TARBALL" "$PACKAGE_NAME"
tar -tzf "$TARBALL" >/dev/null || fail "tar verification failed: $TARBALL"
if command -v sha256sum >/dev/null 2>&1; then
    (cd "$OUTPUT_DIR" && sha256sum "$PACKAGE_NAME.tar.gz")
elif command -v shasum >/dev/null 2>&1; then
    (cd "$OUTPUT_DIR" && shasum -a 256 "$PACKAGE_NAME.tar.gz")
fi
echo "wrote $TARBALL"
