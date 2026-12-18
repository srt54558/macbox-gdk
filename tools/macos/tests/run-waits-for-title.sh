#!/bin/sh
# run.sh stops its Wine prefix only once the title's process, and one the title
# relaunched as, have ended: killing them earlier can leave the GPU stuck.
set -eu
root=$(CDPATH='' cd -- "$(dirname -- "$0")/.." && pwd)
tmp=$(mktemp -d "${TMPDIR:-/tmp}/macbox-run-waits.XXXXXX")
trap 'rm -rf "$tmp"' EXIT
mkdir "$tmp/sessions"
cat > "$tmp/wineserver" <<EOF
#!/bin/sh
[ "\$1" = -k ] && cat "$tmp"/ended-* > "$tmp/order" 2>/dev/null
exit 0
EOF
chmod +x "$tmp/wineserver"
cat > "$tmp/title.py" <<'EOF'
import os, signal, sys, time
name, seconds = sys.argv[1], float(sys.argv[2])
asked = []
signal.signal(signal.SIGTERM, lambda *_: asked.append(1))
open(name + ".up", "w").close()
while not asked:
    time.sleep(0.05)
time.sleep(seconds)
open(os.path.join(os.path.dirname(name), "ended-" + os.path.basename(name)), "w").write(os.path.basename(name) + "\n")
EOF
{
    cat <<EOF
set -eu
tmp='$tmp'; SESSIONS="$tmp/sessions"; WINESERVER="$tmp/wineserver"; WINE_PID=""
target_dir="$tmp"; TARGET=t
EOF
    sed -n '/^# A title that relaunched itself goes on/,/^trap .*TERM$/p' "$root/run.sh"
    cat <<'EOF'
# The relaunched process: a child of launchd with the title's command line.
( python3 "$tmp/title.py" "$tmp/relaunched" 1 "$(printf '%s' "$tmp/t/release/gdk-run.exe" | tr / '\\')" & )
python3 "$tmp/title.py" "$tmp/title" 11 &
WINE_PID=$!
while [ ! -f "$tmp/title.up" ] || [ ! -f "$tmp/relaunched.up" ]; do sleep 0.1; done
: > "$tmp/ready"
wait "$WINE_PID"
EOF
} > "$tmp/run.sh"
sh "$tmp/run.sh" 2> "$tmp/log" &
run=$!
while [ ! -f "$tmp/ready" ]; do sleep 0.1; done
kill -TERM "$run"
status=0
wait "$run" || status=$?
[ "$status" = 143 ] || { cat "$tmp/log"; echo "run.sh ended with $status" >&2; exit 1; }
grep -q '^title$' "$tmp/order" && grep -q '^relaunched$' "$tmp/order" || {
    cat "$tmp/log"
    echo 'the Wine prefix was stopped before the title ended' >&2
    exit 1
}
grep -q 'waiting for the title to stop the GPU (10 s)' "$tmp/log"
echo 'run-waits-for-title: ok'
