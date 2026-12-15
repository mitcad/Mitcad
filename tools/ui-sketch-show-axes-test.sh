#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/sketch/SketchOverlay.cpp app/sketch/SketchOverlay.hpp app/sketch/SketchPalette.cpp
# check-all sources: app/sketch/SketchPalette.hpp app/sketch/SketchController.cpp app/sketch/SketchController.hpp
# check-all sources: app/sketch/SketchPreferences.cpp app/sketch/SketchPreferences.hpp app/sketch/SketchAxes.cpp
# check-all sources: app/sketch/SketchSnap.cpp app/framework/TestDriver.cpp tools/cli
# check-all sources: tools/ui-scripts/sketch-show-axes.mitcad-ui tools/ui-scripts/sketch-show-axes-restart.mitcad-ui
# check-all sources: tools/ui-scripts/sketch-show-axes.json tools/ui-scripts/sketch-show-axes-reopen.mitcad-ui
# The Sketch Palette's Show axes (mitcad#4352, GitHub mitcad/Mitcad#1503)
# through the real UI, on a design that mitcad-cli makes
# (tools/ui-scripts/sketch-show-axes.json). First start, Floating
# (tools/ui-scripts/sketch-show-axes.mitcad-ui): unchecked, the sketch's x
# and y lines are hidden and the origin stays; the hidden x axis shows
# under the pointer, the Line tool still snaps onto it and Sketch
# Dimension still picks it; a new sketch in the same session opens with
# it unchecked. Saved since mitcad#4630 (GitHub mitcad/Mitcad#1610): the
# first start, from an untouched settings profile, opens with it checked; a
# new sketch in another component and a second design window (other.mitcad)
# open with it unchecked, and a toggle in either window is followed by the
# other. Second start, Docked (sketch-show-axes-restart.mitcad-ui): still
# unchecked, the lines hidden; checked again. Third start, Floating
# (sketch-show-axes-reopen.mitcad-ui): checked, the lines drawn.
# In every layout the box shares Show dimensions' row (the Settings section
# is no taller) and no palette row is cut.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sketch-show-axes-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-sketch-show-axes.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100
"$cli" run "$here/ui-scripts/sketch-show-axes.json" --save "$work/axes.mitcad" || exit 1
"$cli" run "$here/ui-scripts/sketch-show-axes.json" --save "$work/other.mitcad" || exit 1
ui_start_display

# run <script> <layout>: the script from its start to its end.
run() {
  export MITCAD_TEST_INPUT=$here/ui-scripts/$1.mitcad-ui
  ui_start_app --ui=qt --no-mcp "--chrome=$2" --open "$work/axes.mitcad"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "sketch show axes driver timed out ($1)"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
}

# same_row <layout>: Show axes' box beside Show dimensions', on its row, and
# no palette row cut.
same_row() {
  local dims axes cut
  dims=$(grep -oE '^Palette paletteDimensions at -?[0-9]+,-?[0-9]+' "$UI_LOG" | tail -1 | sed 's/.*,//')
  axes=$(grep -oE '^Palette paletteAxes at -?[0-9]+,-?[0-9]+' "$UI_LOG" | tail -1 | sed 's/.*,//')
  [ -n "$dims" ] && [ -n "$axes" ] || ui_fail "$1: the palette's boxes were not logged"
  [ "${dims:-0}" -eq "${axes:-1}" ] ||
    ui_fail "$1: Show axes at y $axes, Show dimensions at y $dims: not on one row"
  echo "ok   $1: Show axes on Show dimensions' row (y $axes)"
  cut=$(grep '^Palette rows cut: ' "$UI_LOG" | tail -1)
  case $cut in
    'Palette rows cut: none'*) ;;
    *) ui_fail "$1: ${cut:-no palette rows logged}" ;;
  esac
  echo "ok   $1: no palette row cut"
}

echo "=== First start (Floating)"
run sketch-show-axes floating
ui_expect_log 'Sketch Sketch1 opens with Show axes on' 'Sketch1 opens with its axes'
ui_expect_log 'Show axes off' 'the palette hides the axes'
ui_expect_log 'x axis hidden; y axis hidden' 'the x and y lines hidden, the origin in the view'
ui_expect_log 'Sketch hidden axes drawn: x' 'the hidden x axis drawn under the pointer and while snapped onto'
ui_expect_log 'on the sketch x axis c' 'the Line tool snaps onto the hidden x axis'
ui_expect_log 'point_line_distance' 'Sketch Dimension picks the hidden x axis'
ui_expect_log 'Sketch Sketch2 opens with Show axes off' 'a new sketch follows the choice'
ui_expect_log 'is in Bracket' 'a new sketch in another component, opened with it unchecked'
ui_expect_log 'TestDriver: done' 'Show axes off in every sketch, component and window; snaps and picks unchanged'
same_row floating

echo "=== Second start (Docked)"
run sketch-show-axes-restart docked
ui_expect_log 'Sketch Sketch1 opens with Show axes off' 'the next start keeps the axes hidden'
ui_expect_log 'Show axes on' 'checked again there'
ui_expect_log 'TestDriver: done' 'saved: unchecked at the next start'
same_row docked

echo "=== Third start (Floating)"
run sketch-show-axes-reopen floating
ui_expect_log 'Sketch Sketch1 opens with Show axes on' 'the start after that shows the axes'
ui_expect_log 'TestDriver: done' 'saved: checked at the next start'
same_row floating
ui_finish 'UI sketch show axes'
