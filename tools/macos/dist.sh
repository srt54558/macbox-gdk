#!/bin/sh
# Builds a release of MacBox into ./dist so the launch scripts can run it
# without going through Cargo on every start:
#   dist/gdk-run.exe                          the release build of gdk-run
#   dist/metal/x86_64-windows/macbox_metal.dll  Metal bridge PE stub
#   dist/metal/x86_64-unix/macbox_metal.so      Metal bridge unix side
#   dist/BUILD-INFO                           commit and feature set of the build
#
# Usage:
#   tools/macos/dist.sh            release build
#   MACBOX_DIAGNOSTICS=1 tools/macos/dist.sh   release build with the diagnostics feature
#
# tools/macos/run.sh (and so macbox.sh, prewarm.sh, warm-caches.sh) uses
# dist/ whenever dist/gdk-run.exe exists. Run this again after changing the
# source; MACBOX_BUILD=1 makes run.sh build from source instead.
set -eu
cd "$(dirname "$0")/../.."
ROOT="$PWD"
TARGET=x86_64-pc-windows-gnullvm
DIST="${MACBOX_DIST:-$ROOT/dist}"
export PATH="$HOME/.cargo/bin:${HOMEBREW_PREFIX:-$(brew --prefix 2>/dev/null)}/opt/rustup/bin:$PATH"

# Build with the D3DMetal DXC helper when available, as run.sh does, so the
# build-time shader probes run (crates/gdk-gpu/build.rs).
WINE="${WINE:-$ROOT/target/wine-cx/bin/wine}"
[ -x "$WINE" ] || WINE="$HOME/Library/Caches/macbox-gdk/target/wine-cx/bin/wine"
DXC_LIB="${DXC_LIB:-$(dirname "$WINE")/../lib/external/D3DMetal.framework/Versions/A/Resources/libdxcompiler.dylib}"
if [ -z "${MACBOX_HELPER_DXC:-}" ] && [ -f "$DXC_LIB" ]; then
    helper="$ROOT/target/dxc-d3dmetal"
    mkdir -p "$ROOT/target"
    if [ ! -x "$helper" ] || [ tools/macos/dxc-d3dmetal.sh -nt "$helper" ]; then
        sh tools/macos/dxc-d3dmetal.sh "$helper" || helper=
    fi
    if [ -n "$helper" ]; then
        export DXC_LIB MACBOX_HELPER_DXC="$helper"
    fi
fi

if [ "${MACBOX_DIAGNOSTICS:-0}" = 1 ]; then
    cargo build --release -p gdk-run --features diagnostics --target "$TARGET"
else
    cargo build --release -p gdk-run --target "$TARGET"
fi
target_dir=$(cargo metadata --format-version 1 --no-deps | /usr/bin/plutil -extract target_directory raw -o - -)

stage="$DIST.tmp.$$"
trap 'rm -rf "$stage"' EXIT
rm -rf "$stage"
mkdir -p "$stage"
cp "$target_dir/$TARGET/release/gdk-run.exe" "$stage/gdk-run.exe"

CC_WIN="${CARGO_TARGET_X86_64_PC_WINDOWS_GNULLVM_LINKER:-$ROOT/tools/macos/gnullvm-cc.sh}"
sh tools/macos/metal-bridge.sh "$stage/metal" "$CC_WIN"
# Drop debug-symbol bundles the compiler leaves beside its temp outputs.
find "$stage/metal" -name '*.dSYM' -prune -exec rm -rf {} +

commit=$(git rev-parse --short HEAD 2>/dev/null || echo unknown)
dirty=$(git status --porcelain --untracked-files=no 2>/dev/null | head -n 1)
{
    echo "commit=$commit${dirty:+-dirty}"
    echo "diagnostics=${MACBOX_DIAGNOSTICS:-0}"
    echo "built=$(date -u +%Y-%m-%dT%H:%M:%SZ)"
} > "$stage/BUILD-INFO"

rm -rf "$DIST"
mv "$stage" "$DIST"
trap - EXIT
echo "dist: release build in $DIST ($commit${dirty:+-dirty})"
