#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/sketch app/commands/SketchCommands.cpp tools/cli
# check-all sources: core/sketch core/model-api/src/sketch.rs core/solver
# check-all sources: app/OcctViewer.cpp app/OcctViewer.hpp
# Closed fitted splines and tangents at a chosen end (mitcad#783), through
# the real UI, on a design mitcad-cli makes: Sketch1 (F1) on XY with a
# fitted spline c1 through p2 (-30, -30), p3 (-10, -20) and p4 (10, -30),
# a line c5 from (-70, -60) to its start p2 and a line c7 from its end p4
# to (50, -60), each along the spline's end direction (slope 3/4: the
# tangents hold as drawn, so the spline keeps its shape), two points
# that widen the fitted view, a fitted spline c11 through p12 (20, -20),
# p13 (35, -10), p14 (50, -20) and p15 (65, -10), and one c16 through only
# p17 (-65, -15) and p18 (-45, -10).
#   0. Points over highlights (mitcad#897): the view draws the sketch's
#      points in a layer after the curves and their highlights, against
#      the scene's depth; the spline selected has its curve highlighted,
#      a fit point selected its ball, in that layer over the markers.
#      The overlay paints its own highlight of a selected curve (4 px,
#      over OCCT's scene) and then the curve's point markers over it, a
#      selected point as a ball over them (mitcad#946).
#   1. Tangent: the spline picked near its start and the first line, then
#      near its end and the second line: each tangent records the end it
#      was picked at (p2, p4), so one spline is tangent at both ends. The
#      tips of the spline's handles lie beside the curve there: a click on
#      the curve takes the curve, one on a tip's grip the handle
#      (mitcad#6707).
#   2. Fit Point Spline: four points and a click on the first one close it
#      into one smooth (periodic) spline, one profile.
#   3. Remove Point (mitcad#2326): the context menu's Remove Point takes p13
#      out of c11 and Delete on p14 alone takes it out too: c11 stays,
#      straight through its last two points. Delete on p18, a point of a
#      spline at its least two, deletes it with c16, as before.
#   4. Extrude makes one body of it; saved, the file has the closed spline
#      and both tangents' points.
#
# Runs headless on Xvfb (see ui-test-lib.sh). With a file name, saves a
# screenshot of the selected fitted spline with its points (step 0).
# Usage: tools/ui-sketch-spline-test.sh [shot.png]

source "$(dirname "$0")/ui-test-lib.sh"

SHOT=${1:-}

CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
WORK=$(mktemp -d /tmp/mitcad-ui-sketch-spline.XXXXXX)
FILE=$WORK/spline.mitcad
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT

cat > "$WORK/model.json" << 'EOF'
[
  {"cmd": "sketch.create"},
  {"cmd": "sketch.spline", "sketch": "F1", "points": [[-30, -30], [-10, -20], [10, -30]]},
  {"cmd": "sketch.add_line", "sketch": "F1", "start": [-70, -60], "end": "p2"},
  {"cmd": "sketch.add_line", "sketch": "F1", "start": "p4", "end": [50, -60]},
  {"cmd": "sketch.add_point", "sketch": "F1", "at": [-60, 50]},
  {"cmd": "sketch.add_point", "sketch": "F1", "at": [60, 50]},
  {"cmd": "sketch.spline", "sketch": "F1", "points": [[20, -20], [35, -10], [50, -20], [65, -10]]},
  {"cmd": "sketch.spline", "sketch": "F1", "points": [[-65, -15], [-45, -10]]}
]
EOF
"$CLI" run "$WORK/model.json" --save "$FILE" > "$WORK/cli.log" 2>&1 || { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; }

# The points' markers drawn (Preferences › Sketch › Show sketch points, off
# by default since mitcad#3625), which step 0 paints over the highlights.
mkdir -p "$UI_CONFIG/Mitcad"
printf '[sketch]\nshowSketchPoints=true\n' >> "$UI_CONFIG/Mitcad/Mitcad.conf"
ui_start_display
ui_start_app --open "$FILE"
ui_step "fit (F6)"                       ui_key F6
ui_expect_log "Timeline Sketch1 at" "the timeline is logged"
ui_step "edit Sketch1 (double-click)"    ui_double_click_logged "Timeline Sketch1"
ui_expect_log "Editing sketch F1 (Sketch1)" "Sketch1 is edited"
ui_step "fit (F6)"                       ui_key F6
ui_sync

echo "--- The points over the highlights of their curves"
ui_expect_log "Sketch layers: halos < curves and highlights < points and point highlights; points keep the scene's depth; point highlights over the markers" \
  "the points are drawn after the curves' highlights, the model's depth still hides them"
ui_mark
ui_step "select the spline"              ui_sketch_click -22 -24.32
ui_expect_new "Selected: 1 sketch curve" "the spline selected"
ui_expect_new "Sketch highlights: 1 curve, 0 points" "its highlight in the curves' layer, under its fit points"
ui_expect_new "Sketch overlay: point markers over highlights; 1 curve, 0 points highlighted, 3 markers over them" \
  "the overlay paints the spline's three fit points over its highlight"
ui_sync
if [ -n "$SHOT" ]; then
  ui_capture "$SHOT"
  echo "note: screenshot $SHOT"
fi
ui_mark
ui_step "select its middle fit point"    ui_sketch_click -10 -20
ui_expect_new "Selected: 1 sketch point" "the fit point selected"
ui_expect_new "Sketch highlights: 0 curves, 1 point" "its ball in the points' layer, over the marker"
ui_expect_new "Sketch overlay: point markers over highlights; 0 curves, 1 point highlighted, 0 markers over them" \
  "the overlay paints the fit point's ball"
ui_mark
# Off the x axis, which a click selects (mitcad#899).
ui_step "click where nothing is"         ui_sketch_click 45 15
ui_expect_new "Selected: nothing" "the selection cleared"

echo "--- Tangent at each end of the spline"
# The spline is the natural cubic through its points: x = -30 + 40 t,
# y = -30 - 40 t^3 + 30 t on its first half, mirrored on the second; at
# t = 0.2 and 0.8 it is at (-22, -24.32) and (2, -24.32).
ui_mark
ui_step "tangent (search)"               ui_command "Tangent"
ui_step "pick the spline near its start" ui_sketch_click -22 -24.32
ui_step "pick the first line"            ui_sketch_click -50 -45
ui_expect_new "Added constraint tangent k" "a tangent added"
ui_expect_new "Tangent would apply at p2" "while picking, the glyph is at the end it will use"
ui_expect_new " on c1, c5 at p2" "at the spline's start, where it was picked"
ui_mark
ui_step "pick the spline near its end"   ui_sketch_click 2 -24.32
ui_step "pick the second line"           ui_sketch_click 30 -45
ui_expect_new "Tangent would apply at p4" "while picking, the glyph is at the other end"
ui_expect_new " on c1, c7 at p4" "at the spline's end: tangent at both ends"
# The start's handle tip is a third of the first chord along the tangent, at
# (-23.33, -25): under 1 px from the curve and 6 px from the first click
# above, which took the curve. On the grip itself the handle is picked.
ui_mark
ui_step "pick the handle on its grip"    ui_sketch_click -23.33 -25
ui_expect_new "Sketch overlay picks: c1:p2:after in " "a click on the grip takes the handle, not the curve"
ui_step "drop the pick (Esc)"            ui_key Escape
ui_step "end the tool (Esc)"             ui_key Escape
grep -q "Constraint tangent refused" "$UI_LOG" && ui_fail "a tangent was refused"

echo "--- A closed spline by a click on its first point"
ui_mark
ui_step "spline (search)"                ui_command "Fit Point Spline"
ui_step "spline: 1"                      ui_sketch_click -50 20
ui_step "spline: 2"                      ui_sketch_click -10 10
ui_step "spline: 3"                      ui_sketch_click 30 20
ui_step "spline: 4"                      ui_sketch_click -10 40
ui_step "spline: the first point again"  ui_sketch_click -50 20
ui_expect_new "Fit Point Spline: a click here closes it" "the first point is marked before the click"
ui_expect_new "Added closed spline c19 through 4 points" "the click on the first point closed it"
ui_step "end the tool (Esc)"             ui_key Escape
grep -q "Sketch command sketch.spline refused" "$UI_LOG" && ui_fail "the closed spline was refused"

echo "--- Remove Point on a spline (mitcad#2326)"
ui_mark
ui_step "right-click p13"                ui_sketch_click 35 -10 3
ui_expect_new "Selected: 1 sketch point" "the right click selected the fit point"
ui_expect_new "Context menu: " "context menu opened"
grep "Context menu: " "$UI_LOG" | tail -1 | grep -qE "(:|\|) Remove Point( \||$)" ||
  ui_fail "no Remove Point in the context menu of a spline's fit point"
echo "ok   Remove Point offered for a spline's own point"
ui_mark
ui_step "choose Remove Point"            ui_menu_choose "Remove Point"
ui_expect_new "Removed point p13 from c11" "the point left the spline"
grep -q "Deleted p13" "$UI_LOG" && ui_fail "the spline was deleted with p13"
ui_mark
ui_step "select p14"                     ui_sketch_click 50 -20
ui_expect_new "Selected: 1 sketch point" "the fit point selected"
ui_mark
ui_step "delete (Delete)"                ui_key Delete
ui_expect_new "Removed point p14 from c11" "Delete took the one point out of its spline"
grep -q "Deleted p14" "$UI_LOG" && ui_fail "the spline was deleted with p14"
# Two fit points left: the spline runs straight from (20, -20) to (65, -10).
ui_mark
ui_step "click the spline's middle"      ui_sketch_click 42.5 -15
ui_expect_new "Selected: 1 sketch curve" "the spline stays"
ui_mark
ui_step "select p18"                     ui_sketch_click -45 -10
ui_expect_new "Selected: 1 sketch point" "the end of the two-point spline selected"
ui_mark
ui_step "delete (Delete)"                ui_key Delete
ui_expect_new "Remove Point refused: " "an open fitted spline keeps two points at least"
ui_expect_new "Deleted p18" "Delete deleted the point with its spline, as before"
ui_mark
ui_step "select p15"                     ui_sketch_click 65 -10
ui_expect_new "Selected: 1 sketch point" "a point of the kept spline selected"
ui_mark
ui_step "click where c16 was"            ui_sketch_click -55 -12.5
ui_expect_new "Selected: nothing" "c16 is gone"
ui_mark
ui_step "finish sketch (Ctrl+Enter)"     ui_key ctrl+Return
ui_expect_new "Sketch finished" "sketch finished"

echo "--- One profile, one body"
ui_mark
ui_step "extrude (E)"                    ui_key e
ui_step "type 10"                        ui_type_in "Panel Extrude input distance" "10"
ui_step "OK (Enter)"                     ui_key Return
ui_expect_new "New body Body1 (F2.b0): volume" "the closed spline extruded as one profile"
grep -q "Recompute failed" "$UI_LOG" && ui_fail "a recompute failed"

ui_mark
ui_key ctrl+s
ui_expect_new "Saved $FILE" "saved"
grep -qE '"closed": ?true' "$FILE" || ui_fail "the saved spline is not closed"
echo "ok   the saved spline is closed"
grep -qE '"at": ?"p2"' "$FILE" && grep -qE '"at": ?"p4"' "$FILE" ||
  ui_fail "the saved tangents do not have their points"
echo "ok   the saved tangents have their points"

ui_finish "UI sketch spline test"
