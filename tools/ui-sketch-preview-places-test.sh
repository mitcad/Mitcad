#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/sketch/SketchController.cpp app/sketch/SketchController.hpp
# check-all sources: app/sketch/SketchOverlay.cpp app/sketch/SketchOverlay.hpp app/OcctViewer.cpp
# A Line's preview following the pointer does not work out the sketch's
# places for the UI tests again at each frame (mitcad#2997, GitHub
# mitcad/Mitcad#986: a Line's rubber band trailed fast pointer moves; after
# every frame of it sketch mode laid out every dimension and constraint
# symbol once more for the "Sketch view", "Dimension … text at" and glyph
# lines, which did not change). In a sketch with a dimensioned rectangle,
# with MITCAD_LOG_TIMING:
#   - a Line started and the pointer swept over the view: the overlay is
#     painted for the preview ("Timing view paint layer: …, sketch overlay")
#     and no "Timing sketch view places" line is written;
#   - the end clicked: the line ends where it was clicked, level, with its
#     Horizontal, and the places are worked out again for the changed sketch;
#   - a zoom: the "Sketch view" line follows where the zoom left the view.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sketch-preview-places-test.sh

set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-test-lib.sh"
export MITCAD_LOG_TIMING=1

# sweep: the pointer moved with no button across the sketch from (50, -40)
# to (85, 0) and back, in small steps, as a hand flings it.
sweep() {
  local i fx fy tx ty
  read -r fx fy <<< "$(ui_sketch_at 50 -40)"
  read -r tx ty <<< "$(ui_sketch_at 85 0)"
  for i in $(seq 1 16); do
    xdotool mousemove $((fx + (tx - fx) * i / 16)) $((fy + (ty - fy) * (i % 4) / 4))
    sleep 0.03
  done
  for i in $(seq 16 -1 1); do
    xdotool mousemove $((fx + (tx - fx) * i / 16)) $((ty + (fy - ty) * (i % 3) / 3))
    sleep 0.03
  done
}

ui_start_display
ui_start_app

echo "--- A sketch with a dimension and constraint symbols"
ui_step "create sketch on XY"            ui_create_sketch xy
ui_step "rectangle tool (R)"             ui_key r
ui_step "first corner at the origin"     ui_sketch_click 0 0
ui_step "opposite corner"                ui_sketch_click 40 20
ui_expect_log "Added rectangle 40 x 20 mm at (0, 0)" "a 40 x 20 rectangle"
ui_step "end the tool (Esc)"             ui_key Escape
ui_step "sketch dimension (D)"           ui_key d
ui_step "pick the bottom line"           ui_sketch_click 20 0
ui_step "place the value below it"       ui_sketch_click 20 -10
ui_expect_log "Sketch value editor at" "the value editor opened"
ui_step "type 40"                        xdotool type --delay 40 "40"
ui_step "Enter"                          ui_key Return
ui_expect_log "length d1 = 40 mm" "the dimension is 40 mm"
ui_step "end the tool (Esc)"             ui_key Escape

echo "--- A Line's preview follows the pointer"
ui_step "line tool (L)"                  ui_key l
ui_step "line: start at (60, -20)"       ui_sketch_click 60 -20
ui_mark
ui_step "sweep the pointer"              sweep
PAINTS=$(tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -cE '^Timing view paint layer: [0-9.]+ ms, sketch overlay')
[ "$PAINTS" -ge 4 ] || ui_fail "the sketch overlay was painted only $PAINTS time(s) while the pointer swept"
echo "ok   the preview was painted $PAINTS times"
PLACES=$(tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -c '^Timing sketch view places: ')
[ "$PLACES" -eq 0 ] || ui_fail "the sketch's places were worked out $PLACES time(s) after the preview's frames"
echo "ok   no places worked out after the preview's frames"

echo "--- The end where it is clicked"
ui_mark
ui_step "line: end at (80, -20)"         ui_sketch_click 80 -20
ui_expect_new "from (60, -20) to (80, -20) (horizontal)" "the line ends where clicked, with its Horizontal"
ui_expect_new "Timing sketch view places: " "the places worked out again for the changed sketch"
ui_step "end the tool (Esc)"             ui_key Escape

echo "--- A zoom"
ui_mark
ui_step "zoom in (wheel)"                xdotool mousemove $(ui_view_at 50 50) click 4
ui_expect_new "Sketch view " "the sketch's places logged where the zoom left the view"

ui_finish 'UI sketch places not worked out again for a tool preview'
