#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# Opt-in diagnostic for mitcad#5002 (cloud issue #1906): the 3D view's frame
# times while orbiting, per Preferences › Display › Anti-aliasing choice, at a
# large and a small view size. Not a ctest; it measures, it does not judge.
#
# Usage: bash tools/measure-viewport-aa-linux.sh <output-dir> [design]
#   design: a design to open (the reported one when it is stored); without
#   one, four flat plates (tools/ui-fixtures/viewport-four-plates.json, made
#   with mitcad-cli) stand in for it.
#
# Each run starts the app on a fresh settings file holding only
# view/viewportAntialiasing (the row's stored choice, as after OK), opens the
# design, sizes the window so the view's backing is the size asked for,
# switches to Shaded, fits, orbits one warm-up circle and three measured
# circles (Shift + middle drag, view-pointer), and quits. The numbers are
# the view's own lines (MITCAD_LOG_TIMING=1, OcctViewer::paintView):
#   "Timing frame: <ms> ms, configured-msaa=N; ...; backing=WxH; gpu-sync=S"
#   "Timing frame swap: <ms> ms" (the interval between presented frames)
#   "Timing pointer to frame: <ms> ms, ..." (a move until the frame showing it)
# MITCAD_VIEWPORT_SYNC=1 (the default here) waits for the GL work in each
# frame, so "Timing frame" holds the drawing's own cost.
#
# The window is sized in a first run of its own (calibration): it reads the
# view's backing at a guessed window size and works out the window size that
# gives the asked backing, as the window's chrome around the view depends on
# the layout and the fonts.
#
# Settings (environment):
#   AA_MODES        large view's choices (default "off 2x 4x"; also auto, 8x)
#   AA_SMALL_MODES  small view's choices (default "4x off")
#   AA_LARGE        large backing in device pixels (default 2052x1539)
#   AA_SMALL        small backing in device pixels (default 1088x1048)
#   AA_SCALE        the app's scale, QT_SCALE_FACTOR (default 1.25)
#   AA_MOVES        pointer moves per circle (default 60)
#   UI_APP, UI_CLI  the app and mitcad-cli (default: build/dev)
# Runs on a hidden Xvfb display (ui-test-lib.sh), where Mesa's software
# renderer draws: its times show how the cost grows with pixels and samples,
# not a graphics card's. MITCAD_UI_VISIBLE=1 runs on the current display
# instead (a real graphics card; the screen must hold the large size).
#
# Output: <output-dir>/summary.tsv (one line per run), <run>.log (the app's
# whole log), <run>.samples (the measured lines), calibration.log.

set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
if [ "$#" -lt 1 ] || [ "$#" -gt 2 ]; then
  echo "usage: $0 <output-dir> [design]" >&2
  exit 2
fi
out=$1
design=${2:-}
mkdir -p "$out" || exit 2
out=$(cd "$out" && pwd)

AA_MODES=${AA_MODES:-off 2x 4x}
AA_SMALL_MODES=${AA_SMALL_MODES:-4x off}
AA_LARGE=${AA_LARGE:-2052x1539}
AA_SMALL=${AA_SMALL:-1088x1048}
AA_SCALE=${AA_SCALE:-1.25}
AA_MOVES=${AA_MOVES:-60}

# A screen that holds the large view at the scale (the reporter's 4K one).
UI_SCALE=1
UI_SCREEN_WIDTH=${UI_SCREEN_WIDTH:-3840}
UI_SCREEN_HEIGHT=${UI_SCREEN_HEIGHT:-2160}
. "$here/ui-test-lib.sh"
trap 'ui_cleanup' EXIT
export QT_SCALE_FACTOR=$AA_SCALE
export QT_MESSAGE_PATTERN='%{message}'
export MITCAD_LOG_TIMING=1
export MITCAD_VIEWPORT_SYNC=${MITCAD_VIEWPORT_SYNC:-1}
export MITCAD_TEST_STEP_MS=${MITCAD_TEST_STEP_MS:-16}
export MITCAD_TEST_SETTLE_MS=0
# As a user runs it: without the UI tests' logs of pick places and volumes,
# and with the row's choice deciding (the variable would win over it).
unset MITCAD_LOG_PICKS MITCAD_LOG_VOLUMES MITCAD_VIEWPORT_AA
export UI_WINDOW_WAIT=300

if [ -z "$design" ]; then
  cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
  design=$out/four-plates.mitcad
  "$cli" run "$here/ui-fixtures/viewport-four-plates.json" --save "$design" > "$out/cli.log" 2>&1 ||
    { cat "$out/cli.log" >&2; echo "FAIL: mitcad-cli could not make the four plates" >&2; exit 1; }
fi
[ -f "$design" ] || { echo "FAIL: no design at $design" >&2; exit 2; }

ui_start_display

# settings choice: a fresh settings file with the row's stored choice.
settings() {
  mkdir -p "$UI_CONFIG/Mitcad"
  printf '[view]\nviewportAntialiasing=%s\n' "$1" > "$UI_CONFIG/Mitcad/Mitcad.conf"
}

# run name script log: the app on the design with the script, to its end;
# its whole log kept as log.
run() {
  export MITCAD_TEST_INPUT=$2
  ui_start_app --ui=qt --chrome=floating --open "$design"
  for _ in $(seq 1 3000); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  if kill -0 "$UI_RUNNER" 2> /dev/null; then
    cp "$UI_LOG" "$3"
    ui_stop_app
    echo "FAIL: $1 did not end in 10 minutes (log: $3)" >&2
    return 1
  fi
  wait "$UI_RUNNER"
  local status=$?
  UI_RUNNER=""
  cp "$UI_LOG" "$3"
  if [ "$status" -ne 0 ] || ! grep -q '^TestDriver: done' "$3"; then
    grep -n 'TestDriver' "$3" | tail -20 >&2
    echo "FAIL: $1 did not run to its end (log: $3)" >&2
    return 1
  fi
}

# prepare width height: the steps that size the window and set the scene.
prepare() {
  printf '%s\n' "wait-idle 120" "expect-ever 'Viewport timing environment:' 60" \
    "window-resize $1 $2" "sleep 1000" "command view.style.shaded" "key F6" "sleep 1000" "wait-idle 60"
}

# backing log: the last drawn frame's view backing, "W H".
backing() {
  sed -n 's/^Timing frame: .*backing=\([0-9]*\)x\([0-9]*\).*/\1 \2/p' "$1" | tail -1
}

# window_for WxH: the window size (logical pixels) for that view backing,
# from the calibration's window and backing.
window_for() {
  local w=${1%x*} h=${1#*x}
  awk -v w="$w" -v h="$h" -v s="$AA_SCALE" -v cw="$CAL_W" -v ch="$CAL_H" -v bw="$CAL_BW" -v bh="$CAL_BH" \
    'BEGIN { printf "%d %d\n", cw - bw / s + w / s + 0.5, ch - bh / s + h / s + 0.5 }'
}

echo "--- calibration: the window's chrome around the view"
CAL_W=1700
CAL_H=1300
script=$out/calibration.mitcad-ui
prepare "$CAL_W" "$CAL_H" > "$script"
settings auto
run calibration "$script" "$out/calibration.log" || exit 1
read -r CAL_BW CAL_BH <<< "$(backing "$out/calibration.log")"
if [ -z "${CAL_BW:-}" ] || [ -z "${CAL_BH:-}" ]; then
  echo "FAIL: the calibration logged no frame with its backing (MITCAD_LOG_TIMING)" >&2
  exit 1
fi
echo "window ${CAL_W}x${CAL_H} gives backing ${CAL_BW}x${CAL_BH} at scale $AA_SCALE"

# orbit width height: the measured script, one warm-up circle and three
# measured ones around the view's middle.
orbit() {
  prepare "$1" "$2"
  awk -v n="$AA_MOVES" 'BEGIN {
    print "capture-view-orientation initial"
    print "view-pointer press 62 50 middle shift"
    for (i = 1; i <= 4 * n; ++i) {
      t = i * 6.283185307179586 / n
      printf "view-pointer move %.4f %.4f middle shift\n", 50 + 12 * cos(t), 50 + 12 * sin(t)
      if (i == n) print "set AA_PHASE measured"
      if (i == 2 * n) print "expect-view-orientation ${initial} changed"
    }
    print "set AA_PHASE finished"
    print "view-pointer release 62 50 middle shift"
    print "wait-idle 60"
  }'
}

# stats: count, median, p90 and max of the numbers on stdin.
stats() {
  sort -g | awk '{ v[NR] = $1 } END {
    if (NR == 0) { printf "0\t-\t-\t-"; exit }
    m = NR % 2 ? v[(NR + 1) / 2] : (v[NR / 2] + v[NR / 2 + 1]) / 2
    p = v[int(0.9 * NR + 0.999)]
    printf "%d\t%.2f\t%.2f\t%.2f", NR, m, p, v[NR] }'
}

printf 'run\tchoice\tlogged\tconfigured-msaa\tbacking\tframes\tframe_median_ms\tframe_p90_ms\tframe_max_ms' > "$out/summary.tsv"
printf '\tswaps\tswap_median_ms\tswap_p90_ms\tswap_max_ms\tfps_from_swap_median\tpointer_to_frame_median_ms\n' >> "$out/summary.tsv"

measure() {
  local size=$1 choice=$2 name window w h
  name=$size-$choice
  window=$(window_for "$size")
  read -r w h <<< "$window"
  echo "--- $name: window ${w}x${h}"
  script=$out/$name.mitcad-ui
  orbit "$w" "$h" > "$script"
  settings "$choice"
  run "$name" "$script" "$out/$name.log" || return 1
  awk '/^TestDriver: line [0-9]+: set AA_PHASE measured/ { on = 1; next }
       /^TestDriver: line [0-9]+: set AA_PHASE finished/ { on = 0 }
       on && /^Timing (frame|frame swap|pointer to frame): / { print }' "$out/$name.log" > "$out/$name.samples"
  local logged msaa back frames swaps pointer fps
  logged=$(grep -m1 -E '^Viewport MSAA ' "$out/$name.log" | sed 's/^Viewport MSAA //')
  msaa=$(sed -n 's/^Timing frame: .*configured-msaa=\([0-9]*\);.*/\1/p' "$out/$name.samples" | sort -u | paste -sd, -)
  back=$(sed -n 's/^Timing frame: .*backing=\([0-9x]*\);.*/\1/p' "$out/$name.samples" | sort -u | paste -sd, -)
  frames=$(sed -n 's/^Timing frame: \([0-9.]*\) ms.*/\1/p' "$out/$name.samples" | stats)
  swaps=$(sed -n 's/^Timing frame swap: \([0-9.]*\) ms.*/\1/p' "$out/$name.samples" | stats)
  pointer=$(sed -n 's/^Timing pointer to frame: \([0-9.]*\) ms.*/\1/p' "$out/$name.samples" | stats | cut -f2)
  fps=$(printf '%s\n' "$swaps" | awk -F'\t' '$2 != "-" && $2 > 0 { printf "%.1f", 1000 / $2; exit } { print "-" }')
  printf '%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\n' "$name" "$choice" "$logged" "${msaa:--}" "${back:--}" \
    "$frames" "$swaps" "$fps" "${pointer:--}" >> "$out/summary.tsv"
}

failed=0
for choice in $AA_MODES; do
  measure "$AA_LARGE" "$choice" || failed=1
done
for choice in $AA_SMALL_MODES; do
  measure "$AA_SMALL" "$choice" || failed=1
done

echo "=== $out/summary.tsv"
column -t -s "$(printf '\t')" "$out/summary.tsv" 2> /dev/null || cat "$out/summary.tsv"
glxinfo -B 2> /dev/null | grep -E 'OpenGL renderer|OpenGL version' > "$out/renderer.txt"
echo "renderer (glxinfo on the display used): $(tr '\n' ' ' < "$out/renderer.txt")"
echo "Logs, scripts and samples: $out"
exit "$failed"
