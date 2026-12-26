#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# The timings of a sketch curve's drag (mitcad#4367, after mitcad#4322;
# GitHub mitcad/Mitcad#1440), on xcb (a hidden Xvfb display) and on native
# Wayland (MITCAD_WAYLAND=1 in a headless Weston of its own, never the
# desktop's). The design is the report's: a sketch of a rectangle, a circle
# and an arc (made with mitcad-cli). The in-process test driver
# (MITCAD_TEST_INPUT) opens the sketch from the timeline and drags the
# rectangle's top line up with the button held, in the same way on both
# platforms; MITCAD_LOG_TIMING=1 logs each step's parts.
#
# For each platform it prints, from the press to the drag's end, the count,
# median, 90th percentile and maximum (ms) of "Timing title", "Timing
# sketch drag step", "Timing refresh actions" and "Timing view paint layer
# upload", then the parts of a step (the command, the refresh and its parts)
# and the frames, and how many title lines took more than 1 ms and how many
# drag steps more than 5 ms. --check exits 1 when any did. The drop's
# modified mark counts as the drag's title line (mitcad#4603: the steps
# leave it to the drop), and the worker's own time ("Timing worker") is
# among a step's parts. A step above 5 ms is listed with where its time went
# (mitcad#4899): the command, the worker's part of it, the refresh, and how
# long the window's thread and the worker waited for a processor, which a
# loaded machine takes and not the step's work; the steps above 5 ms without
# that wait are counted too. --check goes by the whole time.
#
# Numbers are a release build's: a debug build's model is many times slower.
#   UI_APP=build/rel/app/mitcad tools/sketch-drag-timing.sh --platform both --check
# A software renderer draws the frames (Mesa's llvmpipe), so the frames and
# the overlay's upload are slower than on a GPU; the steps' model and
# window work do not depend on it.
#
# Outputs (overwritten by the next run): build/sketch-drag-timing/<platform>/
# app.log (the application's log), summary.txt (what is printed).
#
# Usage: tools/sketch-drag-timing.sh [--platform xcb|wayland|both] [--steps N] [--check]
#   --platform  default both; wayland needs Weston (apt-get install weston)
#   --steps     the drag's moves (default 60)
#   --check     exit 1 when a title line took more than 1 ms or a drag step
#               more than 5 ms

set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
ROOT=$(cd "$here/.." && pwd)

PLATFORM=both
STEPS=60
CHECK=0
while [ $# -gt 0 ]; do
  case $1 in
  --platform=*) PLATFORM=${1#--platform=} ;;
  --platform)
    PLATFORM=${2:-}
    shift
    ;;
  --steps=*) STEPS=${1#--steps=} ;;
  --steps)
    STEPS=${2:-}
    shift
    ;;
  --check) CHECK=1 ;;
  *)
    echo "usage: $0 [--platform xcb|wayland|both] [--steps N] [--check]" >&2
    exit 2
    ;;
  esac
  shift
done
case $PLATFORM in
xcb | wayland) ;;
both)
  status=0
  for one in xcb wayland; do
    args=(--platform "$one" --steps "$STEPS")
    [ "$CHECK" = 1 ] && args+=(--check)
    bash "$0" "${args[@]}" || status=1
  done
  exit "$status"
  ;;
*)
  echo "unknown platform '$PLATFORM': xcb, wayland or both" >&2
  exit 2
  ;;
esac
case $STEPS in
'' | *[!0-9]*)
  echo "--steps takes a number" >&2
  exit 2
  ;;
esac

. "$here/ui-test-lib.sh"

if [ "$PLATFORM" = wayland ] && ! command -v weston > /dev/null; then
  echo "note: weston is not installed (apt-get install weston): native Wayland not measured"
  exit 0
fi

CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
OUT=$ROOT/build/sketch-drag-timing/$PLATFORM
mkdir -p "$OUT"
# The compositor's runtime folder too: Wayland wants it private.
chmod 700 "$OUT"
FILE=$OUT/drag.mitcad

# The report's sketch: a rectangle, a circle and an arc.
cat > "$OUT/model.json" << EOF
[
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 40, "height": 25},
  {"cmd": "sketch.add_circle", "sketch": "F1", "center": [70, 10], "diameter": 12},
  {"cmd": "sketch.arc", "sketch": "F1", "mode": "three_point", "start": [50, 40], "through": [60, 48], "end": [70, 40]}
]
EOF
"$CLI" run "$OUT/model.json" --save "$FILE" > "$OUT/cli.log" 2>&1 || {
  cat "$OUT/cli.log"
  ui_fail "mitcad-cli did not make the design"
}

# The driver's script: Sketch1 edited, the pointer at rest, then the top
# line (y = 25) dragged up by 15 mm in STEPS moves.
{
  echo "expect-ever 'Opened .*drag\\.mitcad' 60"
  echo "dblclick-logged 'Timeline Sketch1 at'"
  echo "wait-log 'Editing sketch F1 \\(Sketch1\\)' 30"
  echo "sleep 2000"
  echo "drag-view-points 20,25,0 20,40,0"
  echo "wait-log '^Dragged c' 60"
  echo "sleep 1000"
  echo "quit"
} > "$OUT/drag.mitcad-ui"

export MITCAD_LOG_TIMING=1
export MITCAD_TEST_INPUT=$OUT/drag.mitcad-ui
export MITCAD_TEST_DRAG_STEPS=$STEPS
export MITCAD_TEST_STEP_MS=30
export MITCAD_TEST_SETTLE_MS=0
# As a user runs it: without the UI tests' logs of pick places and volumes.
unset MITCAD_LOG_PICKS MITCAD_LOG_VOLUMES

WESTON_PID=""
stop_weston() {
  if [ -n "$WESTON_PID" ]; then
    kill "$WESTON_PID" 2> /dev/null
    wait "$WESTON_PID" 2> /dev/null
  fi
  WESTON_PID=""
}
trap 'cp -f "$UI_LOG" "$OUT/app.log" 2> /dev/null; ui_cleanup; stop_weston' EXIT

if [ "$PLATFORM" = xcb ]; then
  ui_start_display
  QT_QPA_PLATFORM=xcb env -u WAYLAND_DISPLAY -u MITCAD_WAYLAND \
    "$UI_APP" --no-recovery --ui=qt --no-mcp --chrome=floating --open "$FILE" > "$UI_LOG" 2>&1 &
  UI_RUNNER=$!
else
  # Weston, headless, with its software renderer; no screen blanking (an
  # idle output would stop the frames a client waits for).
  XDG_RUNTIME_DIR=$OUT env -u DISPLAY -u WAYLAND_DISPLAY weston --backend=headless --renderer=pixman \
    --width="${UI_SCREEN_WIDTH:-1600}" --height="${UI_SCREEN_HEIGHT:-1000}" --socket=wl-0 --idle-time=0 \
    --no-config --shell="${UI_WESTON_SHELL:-desktop}" --log="$OUT/weston.log" > /dev/null 2>&1 &
  WESTON_PID=$!
  for _ in $(seq 1 100); do
    [ -S "$OUT/wl-0" ] && break
    kill -0 "$WESTON_PID" 2> /dev/null || break
    sleep 0.1
  done
  [ -S "$OUT/wl-0" ] || {
    cat "$OUT/weston.log"
    ui_fail "Weston did not start"
  }
  export LIBGL_ALWAYS_SOFTWARE=1
  for vendor in /usr/share/glvnd/egl_vendor.d/50_mesa.json /etc/glvnd/egl_vendor.d/50_mesa.json; do
    if [ -f "$vendor" ]; then
      export __EGL_VENDOR_LIBRARY_FILENAMES=$vendor
      break
    fi
  done
  XDG_RUNTIME_DIR=$OUT WAYLAND_DISPLAY=wl-0 MITCAD_WAYLAND=1 env -u DISPLAY -u QT_QPA_PLATFORM -u QT_XCB_GL_INTEGRATION \
    "$UI_APP" --no-recovery --ui=qt --no-mcp --chrome=floating --open "$FILE" > "$UI_LOG" 2>&1 &
  UI_RUNNER=$!
fi

# Until the driver's quit, a failed step, or the app's end.
until=$(($(date +%s) + 300))
while ! grep -q '^TestDriver: quit' "$UI_LOG"; do
  grep -q '^TestDriver: FAIL' "$UI_LOG" && ui_fail "the test driver failed"
  kill -0 "$UI_RUNNER" 2> /dev/null || ui_fail "the app ended before the drag was done"
  [ "$(date +%s)" -lt "$until" ] || ui_fail "the drag was not done in 300 s"
  sleep 0.5
done
for _ in $(seq 1 100); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.1
done

# The drag: from the driver's press to the line that ends it.
first=$(grep -n '^TestDriver: drag-view-points from' "$UI_LOG" | head -1 | cut -d: -f1)
last=$(grep -n '^Dragged c' "$UI_LOG" | tail -1 | cut -d: -f1)
[ -n "$first" ] && [ -n "$last" ] || ui_fail "the log has no drag of a curve"
DRAG=$OUT/drag.log
sed -n "${first},${last}p" "$UI_LOG" > "$DRAG"

# stats name: count, median, 90th percentile and maximum of "Timing <name>:".
stats() {
  sed -n "s/^Timing $1: \\([0-9.]*\\) ms.*/\\1/p" "$DRAG" | sort -g |
    awk -v name="$1" '{ v[NR] = $1 }
      END {
        if (NR == 0) { printf "  %-28s none\n", name; exit }
        printf "  %-28s %4d x  median %8.2f  p90 %8.2f  max %8.2f ms\n", name, NR, v[int((NR + 1) / 2)], v[int((NR * 9 + 9) / 10)], v[NR]
      }'
}
# over name ms: how many "Timing <name>:" lines took more than ms.
over() {
  sed -n "s/^Timing $1: \\([0-9.]*\\) ms.*/\\1/p" "$DRAG" | awk -v limit="$2" '$1 > limit { n++ } END { print n + 0 }'
}

TITLES_OVER=$(over title 1)
# The modified mark, set as the drag ends (mitcad#4603): its title line
# follows the "Dragged" line and counts as the drag's.
MARK=$(sed -n "${last},\$p" "$UI_LOG" | grep -m 1 '^Timing title: .*modified mark')
MARK_MS=$(printf '%s\n' "$MARK" | sed -n 's/^Timing title: \([0-9.]*\) ms.*/\1/p')
if [ -n "$MARK_MS" ] && awk -v v="$MARK_MS" 'BEGIN { exit !(v > 1) }'; then
  TITLES_OVER=$((TITLES_OVER + 1))
fi
STEPS_OVER=$(over 'sketch drag step' 5)
# slow_steps: each step above 5 ms with its parts, and last how many are above
# 5 ms without the waits for a processor ("own <n>"). The parts of a step are
# logged before its own line.
slow_steps() {
  awk '
    function after(text, words,  at) {
      at = index(text, words)
      return at ? substr(text, at + length(words)) + 0 : 0
    }
    /^Timing worker: / { worker = $3; began = after($0, "began after "); held = after($0, "waited for a processor ") }
    /^Timing command: / { command = $3 }
    /^Timing refresh: / { refresh = $3 }
    /^Timing sketch drag step: / {
      n++
      waited = after($0, "waited for a processor ")
      if ($5 > 5) {
        printf "    step %d: %.2f ms: command %.2f (the worker %.2f, begun after %.2f), refresh %.2f; waited for a processor: window %.2f, worker %.2f\n",
          n, $5, command, worker, began, refresh, waited, held
        if ($5 - waited - held > 5) own++
      }
      worker = began = held = command = refresh = 0
    }
    END { print "own " own + 0 }' "$DRAG"
}
SLOW=$(slow_steps)
{
  echo "=== Sketch drag timings on $PLATFORM ($STEPS moves)"
  grep -m 1 '^Display platform: ' "$UI_LOG" | sed 's/^/  /'
  grep -m 1 '^Build: ' "$UI_LOG" | sed 's/^/  /'
  grep -m 1 '^Graphics check: ' "$UI_LOG" | sed 's/^/  /'
  echo "The ticket's four:"
  for name in title 'sketch drag step' 'refresh actions' 'view paint layer upload'; do
    stats "$name"
  done
  echo "The parts of a step:"
  for name in command worker refresh 'refresh snapshot' 'refresh bodies' 'bodies instances' 'refresh sketches' \
    'refresh sketch entities' 'sketch query' 'display sketch entities' 'refresh datums' 'sketch reload' \
    'refresh browser'; do
    stats "$name"
  done
  # What a step built again of the edited sketch and kept of the others
  # (mitcad#4813: only the entities the drag changed are built).
  echo "  last sketch entities: $(grep '^Timing refresh sketch entities: ' "$DRAG" | tail -1 | sed 's/^Timing refresh sketch entities: [0-9.]* ms, *//')"
  echo "  last entities drawn: $(grep '^Timing display sketch entities: ' "$DRAG" | tail -1 | sed 's/^Timing display sketch entities: [0-9.]* ms, *//')"
  echo "The frames:"
  for name in 'view paint layer' frame 'frame swap' 'pointer to frame'; do
    stats "$name"
  done
  echo "  last bodies read: $(grep '^Timing bodies instances: ' "$DRAG" | tail -1 | sed 's/^Timing bodies instances: [0-9.]* ms, *//')"
  echo "  last title: $(grep '^Timing title: ' "$DRAG" | tail -1 | sed 's/^Timing //')"
  # The first step's parts and where the modified mark went (mitcad#4603):
  # the worker's own time apart from the wait, and the mark set as the drag
  # ends, not inside a step.
  echo "  first step: $(grep -m 1 '^Timing sketch drag step: ' "$DRAG" | sed 's/^Timing //')"
  echo "  first command: $(grep -m 1 '^Timing command: ' "$DRAG" | sed 's/^Timing //')"
  echo "  first worker: $(grep -m 1 '^Timing worker: ' "$DRAG" | sed 's/^Timing //')"
  # Every part of the first step (mitcad#4813), to name where its time
  # went: the timing lines up to its "Timing sketch drag step" line.
  echo "  the first step's parts:"
  sed -n '1,/^Timing sketch drag step: /p' "$DRAG" | grep -E '^(Timing|Computing) ' | sed 's/^/    /'
  grep '^Computing sketch.drag' "$DRAG" | sed 's/^/  /'
  echo "  modified mark at the drop: ${MARK#Timing }"
  # Its parts (mitcad#4899), logged before it: the frame's tab and the
  # window's title on the window system, to name what a mark above 1 ms
  # spent its time on.
  sed -n "${last},\$p" "$UI_LOG" | sed -n '1,/^Timing title: .*modified mark/p' |
    grep -E '^Timing frame (tab|title): ' | sed 's/^Timing /    /'
  echo "Title lines above 1 ms: $TITLES_OVER; drag steps above 5 ms: $STEPS_OVER, without the waits for a processor: ${SLOW##*own }"
  printf '%s\n' "$SLOW" | sed '$d'
} | tee "$OUT/summary.txt"
cp -f "$UI_LOG" "$OUT/app.log"
echo "the application's log: $OUT/app.log"

if [ "$CHECK" = 1 ] && { [ "$TITLES_OVER" != 0 ] || [ "$STEPS_OVER" != 0 ]; }; then
  echo "FAIL: $TITLES_OVER title line(s) above 1 ms, $STEPS_OVER drag step(s) above 5 ms on $PLATFORM"
  exit 1
fi
exit 0
