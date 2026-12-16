#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/sketch/DimensionHaloCurves.cpp app/sketch/DimensionHaloCurves.hpp
# check-all sources: app/sketch/SketchOverlay.cpp app/sketch/SketchOverlay.hpp
# check-all sources: app/sketch/ShownDimensions.cpp app/sketch/ShownDimensions.hpp
# check-all sources: app/OcctViewer.cpp app/view/ProjectedCurveWidth.cpp tools/cli
# Sketch curves visible under dimensions (mitcad#4948, Cloud report #1912),
# through the real UI, on a design mitcad-cli makes: a 60 x 40 x 20 block
# (F1, named Box1) and Sketch1 (F2; names count per type) on its top face
# (the sketch's frame is the design's: "Sketch frame in the design") with
# the face's outline projected (x 0 to 60, y 0 to 40), and three
# dimensions:
#   - between two points on the projected sides (0, 25) and (60, 25),
#     placed at y = 35: its extension lines run along the projected sides
#     x = 0 and x = 60 from y = 25 up;
#   - the length of a line under the block (y = -10, x -20 to 80), placed
#     at y = 15: its dimension line crosses the projected sides at y = 15,
#     where no extension line runs;
#   - between two points beside the block (100, 5) and (140, 5), placed at
#     y = -20: it comes near no curve.
# The pixels are read on the side x = 60 only: the sketch's y axis is drawn
# along the side x = 0 and would cover it in any case.
# With Projected line width Thin, Normal and Thick (Preferences › Sketch,
# set in the settings before each start; Thick in the Floating layout):
#   1. Sketch1 edited: "Sketch dimension halos off curves: 2 of 3,
#      projected curves <w> px": the first two dimensions' halos are kept
#      off the curves, the third keeps its whole halo ("Sketch dimension
#      halos: 3 light", as before).
#   2. Pixels of a screen dump on a light and a dark background: where the
#      dimension line crosses the projected side x = 60 the side shows in
#      its own colour in every row round the crossing but the dimension
#      line's own (before, its halo took three rows of the side away); where
#      the extension line runs along it, the side shows in its colour
#      beside the line in every row.
#   3. (Thin) Sketch1 finished and its dimensions shown outside sketch mode
#      (Show Dimensions of its Timeline row): "Shown dimension halos off
#      curves: 2 of 3".
# Runs at device pixel ratio 1 and again at 2 (UI_SCALE, QT_SCALE_FACTOR).
#
# Runs headless on Xvfb (see ui-test-lib.sh). With a folder, saves the
# screen dumps.
# Usage: tools/ui-sketch-dimension-halo-curves-test.sh [shot-folder]
set -uo pipefail
if [ -z "${UI_SCALE:-}" ]; then
  UI_SCALE=1 bash "$0" "$@" || exit 1
  UI_SCALE=2 bash "$0" "$@"
  exit
fi
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
SHOTS=${1:-}
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
WORK=$(mktemp -d "$root/build/ui-sketch-dimension-halo-curves.XXXXXX")
FILE=$WORK/halo-curves.mitcad
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT

echo "=== Device pixel ratio $UI_SCALE"

# Sketch1's entities share one numbering: the points p1 to p4, the line c5
# (its ends p6 and p7), then the dimensions and the projected outline.
cat > "$WORK/model.json" << 'EOF'
[
  {"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [0, 0], "length": 60, "width": 40,
    "height": 20, "operation": "new_body"}},
  {"cmd": "sketch.create", "plane": {"face": "F1:top", "body": "F1.b0"}},
  {"cmd": "sketch.add_point", "sketch": "F2", "at": [0, 25]},
  {"cmd": "sketch.add_point", "sketch": "F2", "at": [60, 25]},
  {"cmd": "sketch.add_point", "sketch": "F2", "at": [100, 5]},
  {"cmd": "sketch.add_point", "sketch": "F2", "at": [140, 5]},
  {"cmd": "sketch.add_line", "sketch": "F2", "start": [-20, -10], "end": [80, -10]},
  {"cmd": "sketch.add_dimension", "sketch": "F2", "dimension": {"type": "horizontal_distance", "a": "p1", "b": "p2"},
   "text": [30, 35]},
  {"cmd": "sketch.add_dimension", "sketch": "F2", "dimension": {"type": "length", "line": "c5"}, "text": [30, 15]},
  {"cmd": "sketch.add_dimension", "sketch": "F2", "dimension": {"type": "horizontal_distance", "a": "p3", "b": "p4"},
   "text": [120, -20]},
  {"cmd": "sketch.project", "sketch": "F2", "source": "F1:top", "body": "F1.b0"}
]
EOF
"$CLI" run "$WORK/model.json" --save "$FILE" > "$WORK/cli.log" 2>&1 || { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; }

# expect_last prefix text what: the last line with the prefix is the text,
# waiting a little for it (lines are logged only when they change).
expect_last() {
  local line=
  for _ in $(seq 1 60); do
    line=$(grep -F -- "$1" "$UI_LOG" | tail -1)
    if [ "${line#*"$1"}" = "$2" ]; then
      echo "ok   $3"
      return
    fi
    sleep 0.1
  done
  ui_fail "$3: the last '$1' line is '$line', expected '$2'"
}

# dump name: a screen dump of the view at rest, kept in the shot folder
# when one is given.
dump() {
  ui_sync
  sleep 1
  xwd -root -silent > "$WORK/$1.xwd" || ui_fail "no screen dump"
  if [ -n "$SHOTS" ]; then
    mkdir -p "$SHOTS"
    convert "$WORK/$1.xwd" "$SHOTS/$1-ratio$UI_SCALE.png"
  fi
}

# expect_side name x y what: in the screen dump `name`, round sketch point
# (x, y) on a projected side (a strip 7 pixels across and 11 along, times
# the ratio), every row but at most the dimension line's own (two at most,
# times the ratio) holds a pixel in the projected curves' color (purple,
# the role's #c27cda: red and blue well above green, also where a curve's
# soft edge is half over the face; the faces, backgrounds, halos and
# dimension lines are grey or blue). On a failure it prints the strip's
# pixels and a wider row through its middle.
expect_side() {
  local at px py w=$((6 * UI_SCALE + 1)) h=$((10 * UI_SCALE + 1)) rows wide=$((40 * UI_SCALE + 1))
  at=$(ui_sketch_at "$2" "$3") || ui_failed_within "$at"
  read -r px py <<< "$at"
  convert "$WORK/$1.xwd" -crop "${w}x${h}+$((px - w / 2))+$((py - h / 2))" +repage -depth 8 txt:- \
    > "$WORK/$1-strip.txt" || ui_fail "$1: $4: no pixels at ($px, $py)"
  rows=$(sed -n 's/^[0-9]*,\([0-9]*\): *(\([0-9.]*\),\([0-9.]*\),\([0-9.]*\).*/\1 \2 \3 \4/p' "$WORK/$1-strip.txt" |
    awk '$2 - $3 >= 25 && $4 - $3 >= 25 { hit[$1] = 1 } END { n = 0; for (r in hit) n++; print n }')
  if [ "${rows:-0}" -lt $((h - 2 * UI_SCALE)) ]; then
    echo "     the strip round ($px, $py), a row each (x from $((px - w / 2))):"
    sed -n 's/^[0-9]*,\([0-9]*\):.*#\([0-9A-Fa-f]\{6\}\).*/\1 \2/p' "$WORK/$1-strip.txt" |
      awk '{ row[$1] = row[$1] " " $2 } END { for (r = 0; r in row; r++) print "     " r ":" row[r] }'
    echo "     the row through ($px, $py) from x $((px - wide / 2)):"
    convert "$WORK/$1.xwd" -crop "${wide}x1+$((px - wide / 2))+$py" +repage -depth 8 txt:- |
      sed -n 's/^\([0-9]*\),[0-9]*:.*#\([0-9A-Fa-f]\{6\}\).*/\1 \2/p' |
      awk '{ line = line " " $2 } END { print "    " line }'
    ui_fail "$1: $4: only ${rows:-0} of $h rows round ($px, $py) show the projected side"
  fi
  echo "ok   $1: $4 ($rows of $h rows show the projected side)"
}

# run width px [app arguments]: one start with Projected line width
# `width` (thin, normal, thick; `px` logical pixels).
run() {
  local width=$1 px=$2
  shift 2
  echo "--- Projected line width $width"
  mkdir -p "$UI_CONFIG/Mitcad"
  printf '[sketch]\nprojectedLineWidth=%s\n' "$width" > "$UI_CONFIG/Mitcad/Mitcad.conf"
  ui_start_app --open "$FILE" "$@"
  ui_expect_log "Timeline Sketch1 at" "the timeline is logged"
  ui_step "edit Sketch1 (double-click)"    ui_double_click_logged "Timeline Sketch1"
  ui_expect_log "Editing sketch F2 (Sketch1)" "Sketch1 is edited"
  ui_step "fit (F6)"                       ui_key F6
  ui_sync
  expect_last "Sketch dimension halos: " "3 light" "the three dimensions have their halos"
  expect_last "Sketch dimension halos off curves: " "2 of 3, projected curves $px px" \
    "two halos kept off the curves at $px px"
  dump "$width-light"
  expect_side "$width-light" 60 15 "the dimension line across the side x = 60"
  expect_side "$width-light" 60 30 "the extension line along the side x = 60"
  ui_step "dark background (search)"       ui_command "Dark Background"
  expect_last "Sketch dimension halos: " "3 dark" "the halos took the dark tone"
  dump "$width-dark"
  expect_side "$width-dark" 60 15 "the dimension line across the side x = 60"
  expect_side "$width-dark" 60 30 "the extension line along the side x = 60"
  ui_step "light background (search)"      ui_command "Light Background"
  expect_last "Sketch dimension halos: " "3 light" "the halos light again"
  if [ "$width" = thin ]; then
    echo "--- Show Dimensions outside sketch mode"
    ui_mark
    ui_step "finish sketch (Ctrl+Enter)"   ui_key ctrl+Return
    ui_expect_new "Sketch finished" "Sketch1 finished"
    ui_mark
    ui_step "right-click Sketch1"          ui_click_logged "Timeline Sketch1" 3
    ui_step "choose Show Dimensions"       ui_menu_choose "Show Dimensions"
    ui_expect_new "Show Dimensions of Sketch1: on" "Show Dimensions turned on"
    expect_last "Shown dimension halos off curves: " "2 of 3" "two shown halos kept off the curves"
  fi
  ui_stop_app
}

ui_start_display
run thin 2
run normal 3
run thick 4 --chrome=floating

ui_finish "UI sketch curves visible under dimensions (mitcad#4948) at device pixel ratio $UI_SCALE"
