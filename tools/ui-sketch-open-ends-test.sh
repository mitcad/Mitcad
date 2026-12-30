#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/sketch/SketchOverlay.cpp app/sketch/SketchOverlay.hpp app/sketch/SketchPalette.cpp
# check-all sources: app/sketch/SketchPalette.hpp app/sketch/SketchController.cpp app/sketch/SketchController.hpp
# check-all sources: app/sketch/SketchModel.cpp app/sketch/SketchModel.hpp app/framework/Theme.cpp
# check-all sources: app/sketch/SketchPreferences.cpp app/sketch/SketchPreferences.hpp
# check-all sources: app/framework/Theme.hpp core/sketch/src/regions.rs core/model-api/src/sketch.rs tools/cli
# check-all sources: core/sketch/src/touching_ends.rs
# check-all sources: tools/ui-scripts/sketch-open-ends.mitcad-ui tools/ui-scripts/sketch-open-ends.json
# check-all sources: tools/ui-scripts/sketch-open-ends-small-window.mitcad-ui
# The Sketch Palette's Show Open Ends (mitcad#5753, GitHub
# mitcad/Mitcad#1810) through the real UI, on a design that mitcad-cli
# makes (tools/ui-scripts/sketch-open-ends.json: a slot with a missed join
# and two lines on their own). In the Floating and the Docked layout
# (tools/ui-scripts/sketch-open-ends.mitcad-ui): unchecked as the edit
# starts; checked, six open ends marked and "Open ends: 6"; the line's end
# dragged onto the arc's, four; Undo six, Redo four; the marks on a dark
# background; a new edit still checked, with its marks and count (mitcad#6296,
# GitHub mitcad/Mitcad#1893); unchecked, no marks and no count, in the next
# edit too; left checked. Then the ends that touch a curve but are not
# attached (mitcad#7657, GitHub mitcad/Mitcad#2050): a circle each, not
# counted, gone once held, a square once off the curve; and an arc drawn
# between two lines with no constraints, whose pictures are read here: its
# ends in circles, the lines' far ends in squares, on a dark and a light
# background.
# The box (Open Ends) has a row of its own between Profiles and Above Sketch,
# and no palette row is cut. Then in a 1024 x 768 window (mitcad#5875,
# tools/ui-scripts/sketch-open-ends-small-window.mitcad-ui): still checked
# after the restart, the box and "Open ends: 6" inside the palette and
# whole; then unchecked there. A layout's two starts share one settings
# profile, which has no choice of Open Ends at the first.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sketch-open-ends-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-sketch-open-ends.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
# A 10 ms tick and a 60 ms settle after an input, in place of 50 and 250 ms,
# as tools/ui-sketch-snap-hold-test.sh (mitcad#7832): the touching ends of
# mitcad#7657 took the test from 17 to 27 s, nearly all of it the driver's
# pauses. The scripts wait for what each step shows (a logged line, the view's
# places, the app at rest), not for a time.
export MITCAD_TEST_STEP_MS=10 MITCAD_TEST_SETTLE_MS=60
# Smooth view transitions off, as there: a sketch's entry and Fit move the
# camera at once, not in a glide of frames that the next input could meet.
mkdir -p "$UI_CONFIG/Mitcad"
printf '\n[view]\nanimate=false\n' >> "$UI_CONFIG/Mitcad/Mitcad.conf"
"$cli" run "$here/ui-scripts/sketch-open-ends.json" --save "$work/open-ends.mitcad" || exit 1
ui_start_display

# run <layout> <script>: the script from its start to its end.
run() {
  export MITCAD_TEST_INPUT=$here/ui-scripts/$2
  ui_start_app --ui=qt --no-mcp "--chrome=$1" --open "$work/open-ends.mitcad"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "sketch open ends driver timed out ($1)"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
}

# rows_whole <run>: no palette row cut where the palette logged them last.
rows_whole() {
  local cut
  cut=$(grep '^Palette rows cut: ' "$UI_LOG" | tail -1)
  case $cut in
    'Palette rows cut: none'*) ;;
    *) ui_fail "$1: ${cut:-no palette rows logged}" ;;
  esac
  echo "ok   $1: no palette row cut"
}

# own_row <layout>: Open Ends below Profiles and above Above Sketch (the Show
# section, mitcad#5804), and no palette row cut.
own_row() {
  local profiles ends above
  profiles=$(grep -oE '^Palette paletteProfiles at -?[0-9]+,-?[0-9]+' "$UI_LOG" | tail -1 | sed 's/.*,//')
  ends=$(grep -oE '^Palette paletteOpenEnds at -?[0-9]+,-?[0-9]+' "$UI_LOG" | tail -1 | sed 's/.*,//')
  above=$(grep -oE '^Palette paletteShowAbove at -?[0-9]+,-?[0-9]+' "$UI_LOG" | tail -1 | sed 's/.*,//')
  [ -n "$profiles" ] && [ -n "$ends" ] && [ -n "$above" ] || ui_fail "$1: the palette's boxes were not logged"
  [ "${profiles:-0}" -lt "${ends:-0}" ] && [ "${ends:-0}" -lt "${above:-0}" ] ||
    ui_fail "$1: Open Ends at y $ends, Profiles at y $profiles, Above Sketch at y $above"
  echo "ok   $1: Open Ends on its row after Profiles (y $ends)"
  rows_whole "$1"
}

# mark_shape <picture> <x> <y>: the mark round the sketch point (mm) of the
# view the log placed last, by the red pixels of its line: a square's are in
# its corners too, a circle's only at its sides. The line runs from 5 to 7 px
# from the mark's middle. That is seldom a pixel's middle, and a drawn end
# lies up to a pixel from the point asked for, where its click was: so the
# middle is taken from the red pixels themselves, and read are the pixels the
# line covers whole there (those beside them are blends with the background).
# A circle does not reach the ones in the corners.
mark_shape() {
  local at px py r
  # In the window, as the picture is: the window's own place left out.
  at=$(X=0 && Y=0 && ui_sketch_at "$2" "$3") || ui_failed_within "$at"
  read -r px py <<< "$at"
  r=$(awk -v s="$UI_SCALE" 'BEGIN { print int(10 * s + 0.5) }')
  convert "$1" -crop "$((2 * r + 1))x$((2 * r + 1))+$((px - r))+$((py - r))" +repage -depth 8 txt:- |
    sed -n 's/^\([0-9]*\),\([0-9]*\): *(\([0-9.]*\),\([0-9.]*\),\([0-9.]*\).*/\1 \2 \3 \4 \5/p' |
    awk -v s="$UI_SCALE" '
      function ceil(v) { return v > int(v) ? int(v) + 1 : int(v) }
      function drawn(x, y) { return red[x, y] > 80 }
      { more = $3 - ($4 > $5 ? $4 : $5) }
      more > 20 { red[$1, $2] = more; sum += more; atX += more * ($1 + 0.5); atY += more * ($2 + 0.5) }
      END {
        if (!sum) { print "none"; exit }
        x = atX / sum; y = atY / sum
        left = ceil(x - 7 * s); right = ceil(x + 5 * s); column = int(x)
        top = ceil(y - 7 * s); bottom = ceil(y + 5 * s); row = int(y)
        sides = drawn(left, row) + drawn(right, row) + drawn(column, top) + drawn(column, bottom)
        corners = drawn(left, top) + drawn(right, top) + drawn(left, bottom) + drawn(right, bottom)
        print (sides != 4 ? "none" : corners == 4 ? "square" : corners ? "unclear" : "circle")
      }'
}

# marks_told_apart <layout>: the V's open ends in squares and its arc's
# touching ends in circles, in both pictures.
marks_told_apart() {
  local background x y want shape
  for background in dark light; do
    while read -r x y want; do
      shape=$(mark_shape "$work/sketch-open-ends-marks-$background.png" "$x" "$y") || ui_failed_within "$shape"
      [ "$shape" = "$want" ] ||
        ui_fail "$1: the mark at ($x, $y) on the $background background: $shape, not $want"
    done <<< $'-24 12 square\n24 12 square\n-18 4 circle\n18 4 circle'
    echo "ok   $1: squares round the open ends, circles round the touching ones on the $background background"
  done
}

for layout in floating docked; do
  ui_layout_pass "$layout" || continue
  echo "=== $layout"
  run "$layout" sketch-open-ends.mitcad-ui
  ui_expect_log 'Show Open Ends on, 6 open ends' "$layout: checked, six open ends"
  ui_expect_log 'Sketch Palette open ends: Open ends: 4' "$layout: the joined slot leaves four"
  ui_expect_log 'Sketch open ends drawn: 4 on a light background' "$layout: the marks on a light background"
  ui_expect_log 'Sketch open ends drawn: 4 on a dark background' "$layout: the marks on a dark background"
  ui_expect_log 'Show Open Ends off, 4 open ends' "$layout: unchecked again"
  ui_expect_log 'TestDriver: done' "$layout: Show Open Ends follows edits, Undo and Redo and stays as set in the next edit"
  ui_expect_log 'Sketch touching ends drawn: 1 on a dark background' "$layout: an end on a line with no constraint has a circle"
  marks_told_apart "$layout"
  own_row "$layout"
  echo "=== $layout, a 1024 x 768 window"
  run "$layout" sketch-open-ends-small-window.mitcad-ui
  ui_expect_log 'Sketch Sketch1 opens with Show open ends on' "$layout, 1024 x 768: the next start opens with it checked"
  ui_expect_log 'Sketch Palette open ends: Open ends: 6' "$layout, 1024 x 768: the count beside the box"
  ui_expect_log "TestDriver: widget whole: 'paletteOpenEnds' " "$layout, 1024 x 768: Show Open Ends inside the palette, whole"
  ui_expect_log "TestDriver: widget whole: 'paletteOpenEndsCount' " "$layout, 1024 x 768: its count inside the palette, whole"
  ui_expect_log 'TestDriver: done' "$layout, 1024 x 768: Show Open Ends in a small window"
  rows_whole "$layout, 1024 x 768"
done
ui_finish 'UI sketch open ends'
