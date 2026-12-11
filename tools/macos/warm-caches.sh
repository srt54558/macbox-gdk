#!/bin/sh
# Warm every shader cache for a title in one go: translate its shaders ahead
# of time (macbox.sh precompile), then launch it once to compile every Metal
# pipeline it creates into the binary archive cache (prewarm.sh).
#
# Usage:
#   tools/macos/warm-caches.sh --cache <dir> --data <dir> [options] <game-dir> [-- <run.sh args>...]
#
# Options:
#   --cache <dir>        Shader cache (MACBOX_CACHE_DIR). Metal binary archives
#                        go in <dir>/metal unless --metal-cache is given.
#   --metal-cache <dir>  Metal binary archive cache (MACBOX_METAL_CACHE)
#   --data <dir>         Runtime data/save dir (MACBOX_DATA_DIR)
#   --exe <file>         Title executable; found from MicrosoftGame.Config, or
#                        the only .exe in <game-dir>, when omitted
#   --jobs <N>           Parallel shader translations for precompile
#   --no-paired-waves    Build caches without paired wave64 lowering (use it
#                        only if you also play with --no-paired-waves)
#   --no-fg              Prewarm without MetalFX frame generation (on by
#                        default, as in the macbox.sh presets for 24+ GiB Macs)
#   --skip-precompile    Only run the prewarm step
#   --skip-prewarm       Only run the precompile step
#
# Environment: MACBOX_PREWARM_TIMEOUT, MACBOX_KEYS, MACBOX_WINDOW_MAX are passed
# on to prewarm.sh.
set -eu
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"

usage() { sed -n '2,25p' "$0" | sed 's/^# \{0,1\}//'; exit "${1:-0}"; }
die() { echo "warm-caches: $*" >&2; exit 1; }
need() { [ $# -ge 2 ] || die "$1 requires a value"; }

CACHE="" METAL="" DATA="" EXE="" JOBS="" GAME=""
PRECOMPILE=1 PREWARM=1
while [ $# -gt 0 ]; do
    case "$1" in
        -h|--help) usage ;;
        --cache) need "$@"; CACHE="$2"; shift 2 ;;
        --metal-cache) need "$@"; METAL="$2"; shift 2 ;;
        --data) need "$@"; DATA="$2"; shift 2 ;;
        --exe) need "$@"; EXE="$2"; shift 2 ;;
        --jobs) need "$@"; JOBS="$2"; shift 2 ;;
        --no-paired-waves) export MACBOX_PAIRED_WAVES=0; shift ;;
        --no-fg) export MACBOX_METALFX_FG=0; shift ;;
        --skip-precompile) PRECOMPILE=0; shift ;;
        --skip-prewarm) PREWARM=0; shift ;;
        --) shift; break ;;
        -*) die "unknown option $1 (see --help)" ;;
        *) [ -z "$GAME" ] || die "more than one game dir given"; GAME="$1"; shift ;;
    esac
done
[ -n "$GAME" ] || usage 1
[ -n "$CACHE" ] || die "--cache is required"
[ -n "$DATA" ] || die "--data is required"
[ -d "$GAME" ] || die "no game dir $GAME"
GAME="$(cd "$GAME" && pwd)"

if [ -z "$EXE" ]; then
    if [ -f "$GAME/MicrosoftGame.Config" ]; then
        name=$(grep -o '<Executable[^>]*Name="[^"]*"' "$GAME/MicrosoftGame.Config" | head -n 1 | sed 's/.*Name="\([^"]*\)".*/\1/')
        [ -n "$name" ] && [ -f "$GAME/$name" ] && EXE="$GAME/$name"
    fi
    if [ -z "$EXE" ]; then
        count=0
        for f in "$GAME"/*.exe; do
            [ -f "$f" ] && { count=$((count + 1)); EXE="$f"; }
        done
        [ "$count" -eq 1 ] || die "could not pick the executable in $GAME; pass --exe"
    fi
fi
[ -f "$EXE" ] || die "no executable $EXE"

export MACBOX_METALFX_FG="${MACBOX_METALFX_FG:-1}"
mkdir -p "$CACHE" "$DATA"
export MACBOX_CACHE_DIR="$(cd "$CACHE" && pwd)"
export MACBOX_DATA_DIR="$(cd "$DATA" && pwd)"
METAL="${METAL:-$MACBOX_CACHE_DIR/metal}"
mkdir -p "$METAL"
export MACBOX_METAL_CACHE="$(cd "$METAL" && pwd)"

echo "warm-caches: game        $GAME"
echo "warm-caches: executable  $EXE"
echo "warm-caches: cache       $MACBOX_CACHE_DIR"
echo "warm-caches: metal cache $MACBOX_METAL_CACHE"
echo "warm-caches: data        $MACBOX_DATA_DIR"
echo "warm-caches: frame gen   $MACBOX_METALFX_FG"

if [ "$PRECOMPILE" = 1 ]; then
    echo "warm-caches: [1/2] translating shaders"
    if [ -n "$JOBS" ]; then
        sh "$ROOT/macbox.sh" precompile --jobs "$JOBS" "$GAME"
    else
        sh "$ROOT/macbox.sh" precompile "$GAME"
    fi
fi

if [ "$PREWARM" = 1 ]; then
    echo "warm-caches: [2/2] compiling Metal pipelines"
    sh "$ROOT/tools/macos/prewarm.sh" "$EXE" "$@"
fi
echo "warm-caches: done. Play with the same --cache-dir, --metal-cache and --data-dir."
