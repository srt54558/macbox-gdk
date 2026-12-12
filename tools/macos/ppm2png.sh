#!/bin/sh
# ppm2png.sh PPM PNG -- convert one of the Metal bridge's captured frames to
# PNG so it can be looked at like a screenshot. The bridge writes binary PPM
# (P6, 8-bit RGB) because that needs no image library; this turns it into a
# PNG with sips (always present on macOS), and falls back to python3 + PIL
# when sips is missing or refuses the file.
#
#   tools/macos/ppm2png.sh /tmp/cap/frame-0001-1765000000.ppm /tmp/cap/1.png
#
# Provenance: the sips/PIL pair is the same one tools/macos/run.sh uses to
# shrink screenshots; nothing new is added to the build.
set -e
ppm="$1"
png="$2"
[ -n "$ppm" ] && [ -n "$png" ] || { echo "usage: $0 PPM PNG" >&2; exit 2; }
[ -f "$ppm" ] || { echo "$0: no such file: $ppm" >&2; exit 2; }
# sips writes a PNG from a P6 PPM directly on macOS 13 and later; -s format
# png keeps the pixels 1:1 (no resize, no colour profile rewrite).
if command -v sips >/dev/null 2>&1 && sips -s format png "$ppm" --out "$png" >/dev/null 2>&1; then
    echo "$png"
    exit 0
fi
# sips needs a real file type; PPM has none on older builds, so hand the bytes
# to Pillow, which reads P6 and writes RGB PNG without an alpha channel.
python3 - "$ppm" "$png" <<'PY'
import sys
try:
    from PIL import Image
except ImportError:
    sys.exit('ppm2png: sips refused the PPM and Pillow is not installed (try: python3 -m pip install pillow)')
src, dst = sys.argv[1], sys.argv[2]
im = Image.open(src)
im.load()
im.convert('RGB').save(dst, 'PNG')
print(dst)
PY
