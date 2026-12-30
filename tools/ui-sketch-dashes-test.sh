#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/view/SketchDashes.cpp app/view/SketchDashLines.cpp app/view/AnchoredDashes.cpp
# check-all sources: app/OcctViewer.cpp app/OcctViewer.hpp app/sketch/SketchOverlay.cpp app/sketch/PointMarkers.cpp
# check-all sources: tools/cli
# Sketch curves' dashes laid on the curves (mitcad#3076, GitHub
# mitcad/Mitcad#1082 and #1085), through the real UI, on a design
# mitcad-cli makes: Sketch1 (F1) on XY with a quarter arc of radius 30 about
# the origin, and Sketch2 (F2) on XY with that arc projected as construction
# geometry, a horizontal (y = -20), a vertical (x = -40) and a diagonal
# construction line, a centre line (x = 50) and a solid line (y = 40).
#   1. Sketch2 edited: the view lays its dashes ("View sketch dash period").
#   2. Pans to the side, up and along a diagonal at a fixed zoom lay none
#      again: the dashes and dash-dots move with their curves.
#   3. The pointer over the horizontal construction line in one of its
#      gaps (half a period from its middle, where a dash is centred): the
#      line is hovered all the same, and the overlay's hover is painted as
#      the view's pieces of the line ("Sketch overlay laid dashes").
#   4. A click there selects it: the view's highlight dashed, the overlay's
#      one stroke of the view's pieces once the pointer is away; the centre
#      line alike, dash-dot; the solid line's hover solid, no pieces.
#   5. A zoom lays the dashes again at their size on the screen.
#
# Runs headless on Xvfb (see ui-test-lib.sh). With a folder, saves
# screenshots of the dashes at rest, hovered, selected and selected under
# the pointer, at two zooms.
# Usage: tools/ui-sketch-dashes-test.sh [shot-folder]

source "$(dirname "$0")/ui-test-lib.sh"

SHOTS=${1:-}
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
WORK=$(mktemp -d "${TMPDIR:-$root/build}/ui-sketch-dashes.XXXXXX") || exit 2
FILE=$WORK/dashes.mitcad
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT

cat > "$WORK/model.json" << 'EOF'
[
  {"cmd": "sketch.create"},
  {"cmd": "sketch.arc", "sketch": "F1", "mode": "center", "center": [0, 0], "start": [30, 0], "end": [0, 30]},
  {"cmd": "sketch.create"},
  {"cmd": "sketch.project", "sketch": "F2", "source": {"sketch": "F1"}, "construction": true},
  {"cmd": "sketch.add_line", "sketch": "F2", "start": [-40, -20], "end": [40, -20], "construction": true},
  {"cmd": "sketch.add_line", "sketch": "F2", "start": [-40, -30], "end": [-40, 30], "construction": true},
  {"cmd": "sketch.add_line", "sketch": "F2", "start": [-30, -35], "end": [40, 35], "construction": true},
  {"cmd": "sketch.add_line", "sketch": "F2", "start": [50, -30], "end": [50, 30], "centerline": true},
  {"cmd": "sketch.add_line", "sketch": "F2", "start": [-30, 40], "end": [30, 40]}
]
EOF
"$CLI" run "$WORK/model.json" --save "$FILE" > "$WORK/cli.log" 2>&1 || { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; }

# shot name: a screenshot into the shot folder, when one is given.
shot() {
  if [ -n "$SHOTS" ]; then
    mkdir -p "$SHOTS"
    ui_capture "$SHOTS/$1.png"
    echo "note: screenshot $SHOTS/$1.png"
  fi
}

# expect_none text what: no line with the text in the log since the mark.
expect_none() {
  if grep -qF -- "$1" < <(tail -n +$((${UI_MARK:-0} + 1)) "$UI_LOG"); then
    ui_fail "$2: '$1' in the log since the mark"
  fi
  echo "ok   $2"
}

# expect_last prefix text what: the last line with the prefix holds the
# text, waiting a little for it (the overlay logs a line only when it
# changes, so the state may already have been logged before a mark).
expect_last() {
  local i line=
  for i in $(seq 1 60); do
    line=$(grep -F -- "$1" "$UI_LOG" | tail -1)
    if [[ $line == *"$2"* ]]; then
      echo "ok   $3"
      return
    fi
    sleep 0.1
  done
  ui_fail "$3: the last '$1' line is '$line'"
}

# The view's sketch dash period in mm, as logged last.
dash_period() {
  grep -o "View sketch dash period [0-9.e+-]*" "$UI_LOG" | tail -1 | awk '{print $5}'
}

ui_start_display
ui_start_app --open "$FILE"
ui_step "fit (F6)"                       ui_key F6
ui_expect_log "Timeline Sketch2 at" "the timeline is logged"
ui_step "edit Sketch2 (double-click)"    ui_double_click_logged "Timeline Sketch2"
ui_expect_log "Editing sketch F2 (Sketch2)" "Sketch2 is edited"
ui_step "fit (F6)"                       ui_key F6
ui_sync
ui_expect_log "View sketch dash period " "the view laid the sketch dashes"
shot rest

echo "--- Pans at a fixed zoom: no dashes laid again"
ui_mark
ui_step "pan to the side (middle drag)"  ui_view_drag 2 50 50 40 50
ui_step "pan up (middle drag)"           ui_view_drag 2 50 50 50 42
ui_step "pan along a diagonal"           ui_view_drag 2 50 50 57 57
ui_sync
expect_none "View sketch dashes laid again" "the pans carried the dashes with their curves"
expect_none "View sketch dash period " "the pans kept the period"
shot panned

echo "--- The hover over a gap of the horizontal construction line"
PERIOD=$(dash_period)
[ -n "$PERIOD" ] || ui_fail "no sketch dash period logged"
# A dash is centred on the line's middle (x = 0); the gap between it and
# the next is centred half a period along.
GAP=$(awk -v p="$PERIOD" 'BEGIN { printf "%.4f", p / 2 }')
ui_step "point at a gap of the line"     xdotool mousemove $(ui_sketch_at "$GAP" -20)
expect_last "Sketch overlay lines: " "1 dashed" "the line hovered over its gap, dashed"
expect_last "Sketch overlay laid dashes: " "1 stroke," "the hover painted as the view's pieces of the line"
shot hovered

echo "--- The line selected"
ui_mark
ui_step "select the line at its gap"     xdotool click 1
ui_expect_new "Selected: 1 sketch curve" "the line selected at its gap"
ui_expect_new "Sketch highlight lines: 1 dashed" "the view's highlight dashed"
shot selected-hovered
ui_step "pointer away"                   xdotool mousemove $(ui_sketch_at 20 -40)
expect_last "Sketch overlay laid dashes: " "1 stroke," "the selection painted as the view's pieces"
shot selected

echo "--- The centre line selected: dash-dot"
ui_mark
ui_step "select the centre line"         ui_sketch_click 50 10
ui_expect_new "Selected: 1 sketch curve" "the centre line selected"
ui_expect_new "Sketch highlight lines: 1 dash-dot" "the view's highlight dash-dot"
ui_step "pointer away"                   xdotool mousemove $(ui_sketch_at 20 -40)
expect_last "Sketch overlay lines: " "1 dash-dot" "the overlay's highlight dash-dot"
expect_last "Sketch overlay laid dashes: " "1 stroke," "the centre line's highlight as the view's pieces"
shot centerline

echo "--- A solid line's hover: solid, no pieces"
ui_mark
ui_step "click where nothing is"         ui_sketch_click 20 -40
ui_expect_new "Selected: nothing" "the selection cleared"
ui_step "point at the solid line"        xdotool mousemove $(ui_sketch_at 10 40)
expect_last "Sketch overlay lines: " "1 solid" "the solid line's hover solid"
expect_last "Sketch overlay laid dashes: " "none" "no pieces for a solid line"

echo "--- A zoom lays the dashes again"
ui_mark
ui_step "zoom out (wheel)"               xdotool mousemove $(ui_view_at 50 50) click --repeat 6 --delay 80 5
ui_sync
ui_expect_new "View sketch dashes laid again: " "the zoom laid the dashes again"
ui_step "point at the line"              xdotool mousemove $(ui_sketch_at 10 -20)
expect_last "Sketch overlay laid dashes: " "1 stroke," "the hover as the view's pieces after the zoom"
shot zoomed-hovered

ui_finish "UI sketch dashes on their curves (mitcad#3076)"
