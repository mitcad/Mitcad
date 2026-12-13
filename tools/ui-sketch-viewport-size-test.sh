#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/sketch/SketchOverlay.cpp app/sketch/SketchOverlay.hpp app/sketch/SketchReadouts.cpp app/sketch/SketchReadouts.hpp
# check-all sources: app/sketch/SketchPreferences.cpp app/sketch/SketchPreferences.hpp app/view/ViewController.cpp
# check-all sources: app/view/PreferencesRestore.cpp app/view/PreferencesTransfer.cpp app/framework/SettingsTransfer.cpp
# check-all sources: app/OcctViewer.cpp app/OcctViewer.hpp tools/cli
# check-all sources: tools/ui-scripts/sketch-viewport-size.mitcad-ui tools/ui-scripts/sketch-viewport-size-restart.mitcad-ui
# check-all sources: tools/ui-scripts/sketch-viewport-size.json tools/ui-scripts/sketch-viewport-size-inch.json
# Preferences › Sketch › Show viewport size (mitcad#3234, GitHub
# mitcad/Mitcad#888) through the real UI, on designs that mitcad-cli makes
# (tools/ui-scripts/sketch-viewport-size.json in mm and
# sketch-viewport-size-inch.json in inches: Sketch1 with a 100 x 50 mm
# rectangle). First start, Floating, a fresh profile
# (tools/ui-scripts/sketch-viewport-size.mitcad-ui): off by default; turned
# on with the sketch open, the readout shows the view's width and height at
# the camera's scale and the sketch's, follows a zoom, a wide and a tall
# window and Perspective (at the target depth) without a pointer move, and
# the badge keeps its click; here also clear of the floating cards. Second
# start, Docked, the design in inches
# (sketch-viewport-size-restart.mitcad-ui): kept, in inches (checked here
# against the extent in mm), then turned off with its row.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sketch-viewport-size-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-sketch-viewport-size.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100
"$cli" run "$here/ui-scripts/sketch-viewport-size.json" --save "$work/size.mitcad" || exit 1
"$cli" run "$here/ui-scripts/sketch-viewport-size-inch.json" --save "$work/size-inch.mitcad" || exit 1
ui_start_display

# run <script> <layout> <design>: the script's start, to its end.
run() {
  export MITCAD_TEST_INPUT=$here/ui-scripts/$1.mitcad-ui
  ui_start_app --ui=qt --no-mcp --chrome="$2" --open "$3"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "sketch viewport size driver timed out ($1)"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
}

# in_sketch: the log up to the script's Finish Sketch step (the cards as
# they were while the readout was shown). Not up to "Sketch finished": the
# sketch hides its badge and gives back the badge's room before that line,
# and the navigation bar moves into the corner again.
in_sketch() { sed -n '1,/^TestDriver: line [0-9]*: command sketch[.]finish/p' "$UI_LOG"; }

# covering x y w h: the floating cards of the last "Floating cards:" line
# while the sketch was open that the rectangle overlaps ("name x,y wxh;
# …"); empty when none.
covering() {
  in_sketch | grep '^Floating cards: ' | tail -1 | sed 's/^[^;]*; //' | tr ';' '\n' | sed 's/^ *//' |
    awk -v x="$1" -v y="$2" -v w="$3" -v h="$4" '
      match($0, /(-?[0-9]+),(-?[0-9]+) ([0-9]+)x([0-9]+)$/) {
        split(substr($0, RSTART), p, /[, x]/)
        cx = p[1]; cy = p[2]; cw = p[3]; ch = p[4]
        if (x < cx + cw && cx < x + w && y < cy + ch && cy < y + h) printf "%s; ", $0
      }'
}

echo "=== First start, Floating"
run sketch-viewport-size floating "$work/size.mitcad"
ui_expect_log 'Preferences: show viewport size on' 'the preference turned on in Preferences › Sketch'
ui_expect_log 'mm at the target depth' 'Perspective: the size at the target depth'
ui_expect_log 'TestDriver: done' 'off by default; on: the view size at its scale, following zoom, resize and projection'
# The last readout's place, clear of every floating card.
read -r -a SIZE <<< "$(in_sketch | grep "^Sketch viewport size '" | tail -1 |
  sed -n "s/.*' at \(-*[0-9]*\),\(-*[0-9]*\) \([0-9]*\)x\([0-9]*\), extent .*/\1 \2 \3 \4/p")"
[ "${#SIZE[@]}" = 4 ] || ui_fail "no viewport size place logged: $(grep "^Sketch viewport size" "$UI_LOG" | tail -1)"
hit=$(covering "${SIZE[0]}" "${SIZE[1]}" "${SIZE[2]}" "${SIZE[3]}")
[ -z "$hit" ] || ui_fail "the viewport size lies under a card: $hit"
echo "ok   the viewport size at ${SIZE[0]},${SIZE[1]} ${SIZE[2]}x${SIZE[3]}, under no card"
# The three rows one width from one left edge, the widest row's
# (mitcad#4493, GitHub mitcad/Mitcad#1573): the badge's and the pointer's
# place's as the last badge line in the sketch gives them.
read -r -a ROWS <<< "$(in_sketch | grep "^Sketch badge '" | tail -1 |
  sed -n "s/.*' at \(-*[0-9]*\),-*[0-9]* \([0-9]*\)x[0-9]*, pointer place \(-*[0-9]*\),-*[0-9]* \([0-9]*\)x[0-9]*, view .*/\1 \2 \3 \4/p")"
[ "${#ROWS[@]}" = 4 ] || ui_fail "no badge place logged in the sketch"
[ "${ROWS[1]}" = "${SIZE[2]}" ] && [ "${ROWS[3]}" = "${SIZE[2]}" ] && [ "${ROWS[0]}" = "${SIZE[0]}" ] &&
  [ "${ROWS[2]}" = "${SIZE[0]}" ] ||
  ui_fail "the rows differ: badge x ${ROWS[0]} ${ROWS[1]} px, pointer's place x ${ROWS[2]} ${ROWS[3]} px, viewport size x ${SIZE[0]} ${SIZE[2]} px"
echo "ok   the badge, the pointer's place and the viewport size ${SIZE[2]} px wide from x ${SIZE[0]}"

echo "=== Second start, Docked, the design in inches"
run sketch-viewport-size-restart docked "$work/size-inch.mitcad"
ui_expect_log 'Preferences: show viewport size off' 'the preference turned off'
ui_expect_log 'TestDriver: done' 'kept across the restart, in inches, Docked; off takes its row away'
# The shown inches are the extent in mm over 25.4 (to the 0.01 in shown).
read -r -a INCH <<< "$(grep "^Sketch viewport size 'view [0-9.]* .* [0-9.]* in' at " "$UI_LOG" | tail -1 |
  sed -n "s/^Sketch viewport size 'view \([0-9.]*\) [^ ]* \([0-9.]*\) in' at .*, extent \([0-9.]*\) x \([0-9.]*\) mm .*/\1 \2 \3 \4/p")"
[ "${#INCH[@]}" = 4 ] || ui_fail "no viewport size in inches logged: $(grep "^Sketch viewport size" "$UI_LOG" | tail -1)"
awk -v w="${INCH[0]}" -v h="${INCH[1]}" -v W="${INCH[2]}" -v H="${INCH[3]}" 'BEGIN {
  dw = w - W / 25.4; dh = h - H / 25.4
  exit !(dw <= 0.006 && dw >= -0.006 && dh <= 0.006 && dh >= -0.006)
}' || ui_fail "the viewport size ${INCH[0]} x ${INCH[1]} in is not the extent ${INCH[2]} x ${INCH[3]} mm"
echo "ok   ${INCH[0]} x ${INCH[1]} in shown for ${INCH[2]} x ${INCH[3]} mm"
ui_finish 'UI sketch viewport size'
