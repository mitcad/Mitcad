#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands app/sketch app/framework/HybridAssembly.cpp
# check-all sources: app/framework/CommandPanel.cpp
# check-all sources: core/model/src/features/thread.rs
# check-all sources: core/model/src/features/hole.rs geometry/src/hole.cpp
# The CREATE group (U4) through the real UI, with the volumes the model
# reports (analytic, or tools/cli/tests/f1_*.json):
#   - Extrude: a thin extrusion (walls centred on the profile), edited to
#     two sides (a negative side ends on the other side, mitcad#765; ends
#     that meet refused); a start offset up
#     to the XY plane; a thin extrusion along
#     an open chain of sketch curves picked in the panel (mitcad#463).
#   - Revolve: two sides about the Y axis.
#   - Hole: a hole clicked on a face, its distances from the two nearest
#     edges typed (mitcad#656), edited to a counterbore through all, then to
#     a Clearance hole for M6 (mitcad#903: Normal fills 6.6, its counterbore
#     11 and 6.4; a typed depth of 8 stays when the size changes to M8 and
#     back, and when the hole opens again; a typed Countersink Diameter is
#     marked and its Reset to size makes it follow the size, mitcad#980),
#     then to
#     a tapered counterdrill, then to a hex press fit for a 5 mm pin at
#     the printed fit press_fit_interference (mitcad#1517: the flats 4.9 mm
#     apart, the parameter created with the hole, Hole Type, Drill Point
#     and Taper hidden, and it opens again as a hex press fit); a
#     counterdrilled, tapered hole at a sketch's
#     circle
#     (as the FreeCAD import makes them) opens for editing with its values
#     and keeps its counterdrill when its taper changes.
#   - Thread: suggested from the cylinder, cosmetic, edited to modelled,
#     then given extra radial and flank clearance, then end chamfers.
#   - Thread on a 5 mm hole (mitcad#691): picked in the open command it
#     suggests M6x1 6H, offers only a hole's classes, and keeps 6H when the
#     size changes (M8, whose minor diameter is far from the hole: the
#     preview and the panel's message warn, mitcad#1262, and the thread is
#     made); selected before Thread from the view's context menu it
#     suggests M6x1 6H too, and the modelled thread is made.
#   - Custom thread (mitcad#893): Thread Type Custom with a typed major
#     diameter (10) and pitch (1.5), Starts 2, modelled, its printed-fit
#     clearances set to 0: the two-start
#     thread of the M10x1.5 profile, whose volume is the single-start one's
#     (thread_modeled in f1_thread.json).
#   - Box, Cylinder, Sphere and Torus placed with a click on XY; New
#     Component.
#   - Emboss (mitcad#458): a rectangle wrapped onto a rod's side and
#     raised, edited to sunk (tools/cli/tests/emboss.json's volumes).
#   - Emboss wrap offsets (mitcad#1259): the Along Axis arrow dragged
#     changes Along Axis, and Along Axis, Around and Rotation typed each
#     preview again; OK keeps them and the volume (the rectangle moved, not
#     changed), and they load for editing.
#   - Emboss by projection (mitcad#1091): two letters of a text projected
#     onto a ball (the face takes the projection by itself) and raised.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-create-test.sh [screenshot.png]
# check-all sources: tools/cli

source "$(dirname "$0")/ui-test-lib.sh"

SHOT=${1:-}
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
WORK=$(mktemp -d /tmp/mitcad-ui-create.XXXXXX)
trap 'ui_cleanup; rm -rf "$WORK"' EXIT
RECT='r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}'

# The models: the block of the T0 models (Sketch1 F1, Extrude1 F2) and
# sketches for the features: a 30 x 20 rectangle at (100, 60) (F3), a 10 x
# 20 one at (150, 0) to revolve about Y (F4), a 20 mm circle at (-50, 20)
# (F5). And a 10 mm rod 20 long (F1, F2) to thread.
cat > "$WORK/profiles.json" << EOF
[
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 60, "height": 40},
  {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": "$RECT"}],
    "extent": {"type": "distance", "distance": 20}, "operation": "new_body"}},
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_rectangle", "sketch": "F3", "corner": [100, 60], "width": 30, "height": 20},
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_rectangle", "sketch": "F4", "corner": [150, 0], "width": 10, "height": 20},
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_circle", "sketch": "F5", "center": [-50, 20], "diameter": 20}
]
EOF
cat > "$WORK/rod.json" << 'EOF'
[
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_circle", "sketch": "F1", "center": [0, 0], "diameter": 10},
  {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": "r{c1}"}],
    "extent": {"type": "distance", "distance": 20}, "operation": "new_body"}}
]
EOF
# An open L of lines (0,0)-(40,0)-(40,30) (Sketch1 F1) for thin walls
# along curves (mitcad#463).
cat > "$WORK/curves.json" << 'EOF'
[
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_line", "sketch": "F1", "start": [0, 0], "end": [40, 0]},
  {"cmd": "sketch.add_line", "sketch": "F1", "start": [40, 0], "end": [40, 30]}
]
EOF
# The demo's 60 x 40 x 20 block (F1, F2) with a hole as the FreeCAD import
# writes one: at the centre of a 6.6 mm circle (Sketch2 F4 on Plane1 F3, the
# top face's plane), counterdrilled 11 mm 3 deep at 90 degrees, tapered 2
# degrees, through all (Hole1 F5).
cat > "$WORK/drilled.json" << EOF
[
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 60, "height": 40},
  {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": "$RECT"}],
    "extent": {"type": "distance", "distance": 20}, "operation": "new_body"}},
  {"cmd": "add_feature", "def": {"type": "construction_plane", "definition": {"type": "offset", "plane": "xy", "distance": 20}}},
  {"cmd": "sketch.create", "plane": "F3"},
  {"cmd": "sketch.add_circle", "sketch": "F4", "center": [30, 20], "diameter": 6.6},
  {"cmd": "add_feature", "def": {"type": "hole", "placement": {"type": "sketch_points", "sketch": "F4", "points": ["c1"]},
    "diameter": 6.6, "kind": {"type": "counterdrill", "diameter": 11, "depth": 3, "angle": 1.5707963267948966},
    "taper": 0.03490658503988659, "flat": true, "extent": {"type": "through_all"}, "flip": false,
    "participants": ["F2.b0"]}}
]
EOF
# hole_volume taper angle: what a 6.6 mm hole through the block's 20 mm
# takes away, its wall leaning in by the taper (degrees), counterdrilled 11
# mm 3 deep with a cone of the full angle (degrees) down to the wall: a
# cylinder and two frusta.
hole_volume() {
  awk -v taper="$1" -v angle="$2" 'BEGIN {
    pi = 3.14159265358979; r = 3.3; R = 5.5; d = 3
    lean = sin(taper * pi / 180) / cos(taper * pi / 180)
    slope = sin(angle * pi / 360) / cos(angle * pi / 360)
    zc = (R - r + d * slope) / (slope - lean); rc = r - zc * lean; rh = r - 20 * lean
    printf "%.6f", pi * (R * R * d + (zc - d) / 3 * (R * R + R * rc + rc * rc) + (20 - zc) / 3 * (rc * rc + rc * rh + rh * rh))
  }'
}
# A rod of diameter 20, 30 long (F1, F2), and on XZ (through its axis) a
# 6 x 6 rectangle from z = 2 to 8 (F3) to emboss on its side.
cat > "$WORK/emboss.json" << EOF
[
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_circle", "sketch": "F1", "center": [0, 0], "diameter": 20},
  {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": "r{c1}"}],
    "extent": {"type": "distance", "distance": 30}, "operation": "new_body"}},
  {"cmd": "sketch.create", "plane": "xz"},
  {"cmd": "sketch.add_rectangle", "sketch": "F3", "corner": [-3, -8], "width": 6, "height": 6}
]
EOF
# A ball 40 across about the origin (Sphere1 F1, Body1), a plane 30 above
# XY (Plane1 F2) and on it the text "Mitcad" 6 high from (-9, 3) (F3),
# off the sphere's pole and seam, to project down onto it (mitcad#1091).
cat > "$WORK/emboss-ball.json" << 'EOF'
[
  {"cmd": "add_feature", "def": {"type": "sphere", "plane": "xy", "center": [0, 0], "diameter": 40,
    "operation": "new_body"}},
  {"cmd": "add_feature", "def": {"type": "construction_plane", "definition": {"type": "offset", "plane": "xy", "distance": 30}}},
  {"cmd": "sketch.create", "plane": "F2"},
  {"cmd": "sketch.add_text", "sketch": "F3", "text": "Mitcad", "at": [-9, 3], "height": 6}
]
EOF
# A 30 x 20 block 6 high (F1, F2) with two 5 mm holes through it, the tap
# drill of M6x1 (mitcad#691): at (-7, 0) (Sketch2 F3, cut by Extrude2 F4)
# and at (7, 0) (Sketch3 F5, cut by Extrude3 F6).
cat > "$WORK/bores.json" << EOF
[
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [-15, -10], "width": 30, "height": 20},
  {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": "$RECT"}],
    "extent": {"type": "distance", "distance": 6}, "operation": "new_body"}},
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_circle", "sketch": "F3", "center": [-7, 0], "diameter": 5},
  {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F3", "region": "r{c1}"}],
    "extent": {"type": "through_all"}, "operation": "cut", "participants": ["F2.b0"]}},
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_circle", "sketch": "F5", "center": [7, 0], "diameter": 5},
  {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F5", "region": "r{c1}"}],
    "extent": {"type": "through_all"}, "operation": "cut", "participants": ["F2.b0"]}}
]
EOF
for model in profiles rod drilled emboss emboss-ball curves bores; do
  "$CLI" run "$WORK/$model.json" --save "$WORK/$model.mitcad" > "$WORK/cli.log" 2>&1 ||
    { cat "$WORK/cli.log"; ui_fail "mitcad-cli $model"; }
done

ui_start_display
# Parts built over the origin, beside which an origin plane is clicked:
# the origin as 100 mm Centered squares (ui_origin_in_millimeters,
# mitcad#1748).
ui_origin_in_millimeters

echo "=== Extrude and Revolve"
ui_start_app --open "$WORK/profiles.mitcad"
ui_step "fit (F6)"                         ui_key F6

echo "--- A thin extrusion of the rectangle at (100, 60)"
ui_step "extrude (E)"                      ui_key e
ui_expect_log "Extrude Profiles: 1 profile [profile r{c1} of F5]" "the newest profile taken"
ui_expect_log "Pick profile F3/" "profiles can be picked"
ui_step "take the circle away"             ui_click_pick "profile F5/"
ui_expect_log "Extrude Profiles: nothing" "circle taken away"
ui_step "pick the rectangle"               ui_click_pick "profile F3/"
ui_expect_log "Extrude Profiles: 1 profile [profile $RECT of F3]" "rectangle picked"
ui_step "Thin Extrude"                     ui_choose "Panel Extrude input type" 1
ui_expect_log "Extrude: Type = Thin Extrude" "thin chosen"
ui_step "wall in the centre"               ui_choose "Panel Extrude input wall" 1
ui_expect_log "Extrude: Wall Location = Center" "centred wall"
ui_step "thickness 2"                      ui_type_in "Panel Extrude input thickness" "2"
ui_step "distance 10"                      ui_type_in "Panel Extrude input distance" "10"
ui_expect_log "Extrude Distance: 10 = 10 mm" "distance typed"
ui_expect_log "Preview Extrude: ok" "previewed"
ui_step "OK (Enter)"                       ui_key Return
ui_expect_log "Added thin extrude (New Body), distance 10" "thin extrusion added"
# Walls 2 thick round 30 x 20: (32 x 22 - 28 x 18) x 10.
ui_expect_volume "New body Body2 (F6.b0): volume \([0-9.]*\) mm3" 2000 "thin walls"

echo "--- Edited to two sides: 10 up and -4 (from 4 to 10 up), then 5 down"
ui_step "double-click Extrude2"            ui_double_click_logged "Timeline Extrude2"
ui_expect_log "Editing F6 with Extrude" "editing Extrude2"
ui_expect_log "Extrude Wall Thickness: 2 mm" "the thickness came from the feature"
ui_mark
ui_step "Two Sides"                        ui_click_logged "Panel Extrude input direction=two_sides"
ui_expect_new "Extrude: Direction = Two Sides" "two sides chosen" 30
ui_expect_new "Preview Extrude: ok" "two sides previewed" 30
# A negative side ends on the other side's side (mitcad#765): with 10 up,
# -10 meets side one's end and is refused, -4 leaves walls from 4 to 10.
ui_mark
ui_step "side two -10"                     ui_type_in "Panel Extrude input distance2" "-10"
ui_expect_new "Panel Extrude error: The two sides overlap: Distance and Distance 2 must add up to more than zero (a negative distance ends on the other side)" \
  "ends that meet refused" 30
ui_mark
ui_step "side two -4"                      ui_type_in "Panel Extrude input distance2" "-4"
ui_expect_new "Preview Extrude: ok" "side two -4 previewed" 30
# Side two's wall is side one's until it is changed.
ui_expect_log "Extrude Wall Thickness 2: 2 mm" "side two's wall as side one's"
ui_mark
ui_step "OK (Enter)"                       ui_key Return
ui_expect_new "Edited F6" "Extrude2 edited" 30
# 6 mm of walls off the sketch plane: 200 x 6.
ui_expect_volume "Body Body2 (F6.b0): volume 2000.000 -> \([0-9.]*\) mm3" 1200 "6 mm of walls off the sketch"
ui_mark
ui_step "double-click Extrude2"            ui_double_click_logged "Timeline Extrude2"
ui_expect_new "Editing F6 with Extrude" "editing Extrude2 again" 30
ui_mark
ui_step "side two 5"                       ui_type_in "Panel Extrude input distance2" "5"
ui_expect_new "Preview Extrude: ok" "side two 5 previewed" 30
ui_mark
ui_step "OK (Enter)"                       ui_key Return
ui_expect_new "Edited F6" "Extrude2 edited again" 30
ui_expect_volume "Body Body2 (F6.b0): volume 1200.000 -> \([0-9.]*\) mm3" 3000 "15 mm of walls"

echo "--- Revolve: two sides about Y, 90 and 45 degrees"
ui_step "revolve (search)"                 ui_command "Revolve"
ui_step "the profiles input"               ui_click_logged "Panel Revolve input profiles"
ui_step "take the circle away"             ui_click_pick "profile F5/"
ui_step "pick the 10 x 20 rectangle"       ui_click_pick "profile F4/"
ui_expect_log "Revolve Profiles: 1 profile [profile $RECT of F4]" "rectangle picked"
ui_step "the axis input"                   ui_click_logged "Panel Revolve input axis"
ui_show_origin
ui_step "pick the Y axis"                  ui_click_logged "Datum y"
ui_expect_log "Revolve Axis: 1 axis [axis y]" "Y axis picked"
ui_step "Angle"                            ui_choose "Panel Revolve input type" 1
ui_step "Two Sides"                        ui_choose "Panel Revolve input direction" 1
ui_expect_log "Revolve: Direction = Two Sides" "two sides chosen"
ui_expect_log "Manipulator Revolve angle at" "the angle has a ring"
ui_step "side two 45"                      ui_type_in "Panel Revolve input angle2" "45"
ui_expect_log "Preview Revolve: ok" "previewed"
ui_step "OK (Enter)"                       ui_key Return
ui_expect_log "Added revolve (New Body), angle 90 deg" "revolve added"
# 135 of 360 degrees of the ring between radii 150 and 160, 20 high.
ui_expect_volume "New body Body3 (F7.b0): volume \([0-9.]*\) mm3" \
  "$(awk 'BEGIN { printf "%.6f", 0.375 * 3.14159265358979 * (160^2 - 150^2) * 20 }')" "revolved ring"

echo "--- Extrude from 25 below XY up to it"
ui_step "extrude (E)"                      ui_key e
ui_expect_log "Extrude Profiles: 1 profile [profile r{c1} of F5]" "the circle taken"
ui_step "Offset start"                     ui_click_logged "Panel Extrude input start=offset"
ui_step "offset -25"                       ui_type_in "Panel Extrude input start_offset" "-25"
ui_expect_log "Extrude Offset: -25 = -25 mm" "start offset typed"
ui_step "To Object"                        ui_click_logged "Panel Extrude input extent=to_object"
ui_expect_log "Extrude: Extent = To Object" "to object chosen"
ui_expect_log "Datum xy at" "the object input takes planes"
ui_step "pick XY"                          ui_click_logged "Datum xy"
ui_expect_log "Extrude Object: 1 plane [plane xy]" "XY the object"
ui_expect_log "Preview Extrude: ok" "previewed"
ui_step "OK (Enter)"                       ui_key Return
ui_expect_log "Added extrude (New Body), distance to object" "extrusion added"
ui_expect_volume "New body Body4 (F8.b0): volume \([0-9.]*\) mm3" 7853.981634 "25 mm of the circle"
[ -n "$SHOT" ] && ui_capture "$SHOT"
grep -q "Recompute failed" "$UI_LOG" && ui_fail "a recompute failed"
ui_stop_app

echo "=== Thin walls along an open chain of sketch curves (mitcad#463)"
ui_start_app --open "$WORK/curves.mitcad"
ui_step "fit (F6)"                         ui_key F6
ui_step "extrude (E)"                      ui_key e
ui_expect_log "Extrude Profiles: nothing" "no profile to take"
ui_step "Thin Extrude"                     ui_choose "Panel Extrude input type" 1
ui_expect_log "Extrude: Type = Thin Extrude" "thin chosen"
ui_step "pick the first line"              ui_click_logged "Sketch entity F1/c1"
ui_expect_log "Extrude Profiles: 1 sketch curve" "one line picked"
# A new Extrude starts at 0 mm and builds nothing (mitcad#2481).
ui_step "distance 10 mm"                   ui_type_in "Panel Extrude input distance" "10 mm"
ui_expect_log "Preview Extrude: ok" "the first line previewed"
# The preview of the first line, the design's first body, leaves the view
# as it was (mitcad#467): the second line is picked right away where it
# was logged.
ui_step "pick the second line"             ui_click_logged "Sketch entity F1/c4"
ui_expect_log "Extrude Profiles: 2 sketch curves" "the open chain picked"
ui_step "thickness 2"                      ui_type_in "Panel Extrude input thickness" "2"
ui_step "distance 10"                      ui_type_in "Panel Extrude input distance" "10"
ui_expect_log "Preview Extrude: ok" "previewed"
ui_step "OK (Enter)"                       ui_key Return
ui_expect_log "Added thin extrude (New Body), distance 10" "thin extrusion along the curves added"
# Side 1, to the right of the L as it bends left: round the outside of the
# corner, mitred: (2 x 40 + 2 x 30 + 2 x 2) x 10.
ui_expect_volume "New body Body1 (F2.b0): volume \([0-9.]*\) mm3" 1440 "walls along the L"
grep -q "Recompute failed" "$UI_LOG" && ui_fail "a recompute failed"
ui_stop_app

echo "=== Hole"
ui_start_app --demo
ui_step "fit (F6)"                         ui_key F6
ui_step "hole (H)"                         ui_key h
ui_expect_log "Command Hole started" "hole started"
read -r hx hy <<< "$(ui_pick_at "face F2.b0/F2:end($RECT)")"
ui_step "click the top face"               xdotool mousemove "$hx" "$hy" click 1
ui_expect_log "Hole Place On: 1 face" "the face picked"
ui_expect_log "Place Hole: face face F2:end(" "measured from two of its edges"
ui_expect_log "Value box Hole at_offset1 at " "the distances are dimensions in the view"
ui_step "distance 1: 15"                   ui_type_in "Panel Hole input at_offset1" "15"
ui_step "distance 2: 20"                   ui_type_in "Panel Hole input at_offset2" "20"
ui_step "diameter 10"                      ui_type_in "Panel Hole input diameter" "10"
ui_expect_log "Manipulator Hole depth at" "the depth has an arrow"
ui_expect_log "Preview Hole: ok" "previewed"
ui_step "OK (Enter)"                       ui_key Return
ui_expect_log "Added 1 hole(s) (simple), diameter 10" "hole added"
# A hole of hole_simple_distance: 864.0506 mm3.
ui_expect_volume "Body Body1 (F2.b0): volume 48000.000 -> \([0-9.]*\) mm3" \
  "$(awk 'BEGIN { printf "%.6f", 48000 - (48000 - 47135.94936549554) }')" "one hole"

echo "--- Edited to counterbores through all (hole_counterbore)"
ui_step "double-click Hole1"               ui_double_click_logged "Timeline Hole1"
ui_expect_log "Editing F3 with Hole" "editing Hole1"
ui_step "All"                              ui_choose "Panel Hole input extent" 2
ui_step "Counterbore"                      ui_choose "Panel Hole input type" 1
ui_step "diameter 6.6"                     ui_type_in "Panel Hole input diameter" "6.6"
ui_step "counterbore 11"                   ui_type_in "Panel Hole input cb_diameter" "11"
ui_step "6.4 deep"                         ui_type_in "Panel Hole input cb_depth" "6.4"
ui_expect_log "Preview Hole: ok" "previewed"
ui_step "OK (Enter)"                       ui_key Return
ui_expect_log "Edited F3" "Hole1 edited"
ui_expect_volume "Body Body1 (F2.b0): volume [0-9.]* -> \([0-9.]*\) mm3" \
  "$(awk 'BEGIN { printf "%.6f", 48000 - (48000 - 46926.50522389775) }')" "a counterbore"

echo "--- Edited to a Clearance hole for M6, its counterbore 8 deep (mitcad#903)"
ui_mark
ui_step "double-click Hole1"               ui_double_click_logged "Timeline Hole1"
ui_expect_new "Editing F3 with Hole" "editing Hole1 again"
ui_step "Clearance"                        ui_choose "Panel Hole input tap" 2
ui_expect_new "Hole: Hole Tap Type = Clearance" "Clearance chosen"
ui_expect_new "Hole sizes for M6 normal: diameter 6.6 mm, cb_diameter 11 mm, cb_depth 6.4 mm" \
  "M6 Normal fills the hole 6.6 and its counterbore 11 and 6.4"
for input in clearance_size clearance_fit; do
  grep "Panel Hole input $input at" "$UI_LOG" | tail -1 | grep -q "(hidden)" && ui_fail "$input hidden"
done
ui_step "8 deep"                           ui_type_in "Panel Hole input cb_depth" "8"
ui_expect_new "Hole cb_depth typed: kept when the size changes" "the typed depth is kept"
ui_mark
ui_step "Screw Size M8"                    ui_choose "Panel Hole input clearance_size" 1
ui_expect_new "Hole: Screw Size = M8" "M8 chosen"
ui_expect_new "Hole sizes for M8 normal: diameter 9 mm, cb_diameter 15 mm, cs_diameter" "M8 fills 9 and 15"
ui_expect_new "; kept cb_depth" "the typed depth stays at M8"
ui_mark
ui_step "Screw Size M6"                    ui_choose "Panel Hole input clearance_size" -1
ui_expect_new "Hole sizes for M6 normal: diameter 6.6 mm, cb_diameter 11 mm, cs_diameter" "back to 6.6 and 11"
ui_expect_new "; kept cb_depth" "the typed depth stays at M6"
# A typed Countersink Diameter no longer follows the size (mitcad#980): it
# is marked in its field, and the mark's Reset to size makes it follow
# again; back to the counterbore for the volume.
ui_mark
ui_step "Countersink"                      ui_choose "Panel Hole input type" 1
ui_expect_new "Hole: Hole Type = Countersink" "countersink chosen"
ui_step "countersink 17"                   ui_type_in "Panel Hole input cs_diameter" "17"
ui_expect_new "Hole cs_diameter typed: kept when the size changes" "the typed countersink is kept"
ui_expect_new "Panel Hole cs_diameter mark: Typed: does not follow the size" "and marked"
ui_expect_new "Panel Hole mark cs_diameter at " "its mark is in the field"
# The typed countersink's field, with its step buttons, fx and the mark,
# shows an ordinary value whole at the panel's width, under its label where
# beside it the value would be cut (mitcad#2688, GitHub mitcad/Mitcad#784).
ui_expect_new "Panel Hole inputs" "the Hole panel's inputs logged with the mark"
grep -F "Panel Hole inputs" "$UI_LOG" | tail -1 | grep -qF "Panel Hole inputs: none clipped" ||
  ui_fail "an input of the Hole panel is clipped with the countersink's mark: $(grep -F 'Panel Hole inputs' "$UI_LOG" | tail -1)"
echo "ok   no input of the Hole panel clipped with the countersink's mark"
ui_mark
ui_step "Screw Size M8"                    ui_choose "Panel Hole input clearance_size" 1
ui_expect_new "; kept cb_depth, cs_diameter" "the typed countersink stays at M8"
tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -qF "Panel Hole cs_diameter mark cleared" &&
  ui_fail "the typed countersink lost its mark at M8"
ui_mark
ui_step "Reset to size"                    ui_click_logged "Panel Hole mark cs_diameter"
ui_expect_new "Hole cs_diameter reset: follows the size" "Reset to size"
ui_expect_new "cs_diameter 17.92 mm" "the countersink follows M8 again"
ui_expect_new "Panel Hole cs_diameter mark cleared" "no longer marked"
ui_mark
ui_step "Screw Size M6"                    ui_choose "Panel Hole input clearance_size" -1
ui_expect_new "cs_diameter 13.44 mm" "and M6"
# Inch screws (mitcad#3034): Screw Standard Inch starts at 1/4, ASME
# B18.2.8's normal fit 0.281 in, the socket head's counterbore 7/16 in and
# the flat head's countersink 0.531 in at 82 degrees; the typed depth stays.
# Metric again: M6.
ui_mark
ui_step "Screw Standard Inch"              ui_choose "Panel Hole input clearance_family" 1
ui_expect_new "Hole screw standard inch: size 1/4" "1/4 chosen with Inch"
ui_expect_new "Hole sizes for 1/4 normal: diameter 7.1374 mm, cb_diameter 11.1125 mm" \
  "1/4 Normal fills the hole 0.281 in and its counterbore 7/16 in"
ui_expect_new "cs_diameter 13.4874 mm, cs_angle 82" "and the 82-degree countersink 0.531 in"
ui_expect_new "; kept cb_depth" "the typed depth stays at 1/4"
ui_mark
ui_step "Screw Standard Metric"            ui_choose "Panel Hole input clearance_family" -1
ui_expect_new "Hole screw standard metric: size M6" "M6 again with Metric"
ui_expect_new "cs_diameter 13.44 mm, cs_angle 90" "the 90-degree countersink again"
ui_step "Counterbore"                      ui_choose "Panel Hole input type" -1
ui_expect_new "Hole: Hole Type = Counterbore" "the counterbore again"
ui_expect_new "Preview Hole: ok" "previewed"
ui_step "OK (Enter)"                       ui_key Return
ui_expect_new "Edited F3" "Hole1 edited to a clearance hole"
# The block less a 6.6 mm hole through it and an 11 mm counterbore 8 deep.
ui_expect_volume "Body Body1 (F2.b0): volume [0-9.]* -> \([0-9.]*\) mm3" \
  "$(awk 'BEGIN { printf "%.6f", 48000 - 3.141592653589793 * (3.3 * 3.3 * 12 + 5.5 * 5.5 * 8) }')" \
  "an M6 clearance hole, its counterbore 8 deep"

echo "--- Edited to counterdrills, tapered 2 degrees"
ui_mark
ui_step "double-click Hole1"               ui_double_click_logged "Timeline Hole1"
ui_expect_new "Editing F3 with Hole" "editing Hole1 again"
ui_expect_new "Panel Hole choices:" "the edited Hole choices are logged"
hole_choices=$(sed -n "$((UI_MARK + 1)),\$s/^Panel Hole choices: //p" "$UI_LOG" | tail -n 1)
for choice in tap=clearance drill=angle clearance_family=metric clearance_size=M6 clearance_fit=normal; do
  [[ ", $hole_choices, " == *", $choice, "* ]] ||
    ui_fail "the edited M6 clearance hole should have $choice: $hole_choices"
done
echo "ok   it opens as an M6 clearance hole, its Screw Standard Metric (mitcad#3034)"
ui_expect_new "Hole values kept from the size: cb_depth" "with its typed depth kept"
ui_step "Counterdrill"                     ui_choose "Panel Hole input type" 2
ui_expect_new "Hole: Hole Type = Counterdrill" "counterdrill chosen"
ui_expect_new "Panel Hole input cd_angle at" "its diameter, depth and angle shown"
ui_step "counterdrill 11"                  ui_type_in "Panel Hole input cd_diameter" "11"
ui_step "3 deep"                           ui_type_in "Panel Hole input cd_depth" "3"
ui_step "taper 2 degrees"                  ui_type_in "Panel Hole input taper" "2"
ui_expect_new "Hole Taper Angle: 2 = 2 deg" "the taper typed"
ui_expect_new "Preview Hole: ok" "previewed"
ui_step "OK (Enter)"                       ui_key Return
ui_expect_new "Edited F3" "Hole1 edited to counterdrills"
ui_expect_new "Body Body1 (F2.b0): volume" "the block measured"
ui_expect_volume "Body Body1 (F2.b0): volume [0-9.]* -> \([0-9.]*\) mm3" \
  "$(awk -v one="$(hole_volume 2 90)" 'BEGIN { printf "%.6f", 48000 - one }')" "a tapered counterdrill"

echo "--- Edited to a hex press fit for a 5 mm pin (mitcad#1517)"
ui_mark
ui_step "double-click Hole1"               ui_double_click_logged "Timeline Hole1"
ui_expect_new "Editing F3 with Hole" "editing Hole1 again"
ui_step "Press Fit"                        ui_choose_text "Panel Hole input tap" "Press"
ui_expect_new "Hole: Hole Tap Type = Press Fit" "Press Fit chosen"
for input in press_shape interference press_angle; do
  grep "Panel Hole input $input at" "$UI_LOG" | tail -1 | grep -q "(hidden)" && ui_fail "$input hidden"
done
for input in type drill taper cd_diameter; do
  grep "Panel Hole input $input at" "$UI_LOG" | tail -1 | grep -q "(hidden)" || ui_fail "$input still shown"
done
# Press Fit offers the printed fit in Interference (typed, the name would
# open the field's suggestions, whose Enter creates a parameter).
ui_expect_new "Hole interference: the printed fit press_fit_interference" "the printed fit offered"
ui_expect_new "Hole Interference: press_fit_interference = 0.1 mm" "the interference is the printed-fit parameter"
ui_step "diameter 5"                       ui_type_in "Panel Hole input diameter" "5"
ui_expect_new "Preview Hole: ok" "previewed"
ui_step "OK (Enter)"                       ui_key Return
ui_expect_new "Edited F3" "Hole1 edited to a hex press fit"
ui_expect_new "Created user parameter press_fit_interference = 0.1 mm" "press_fit_interference created with the hole" 30
# The block less a hex whose flats are 4.9 mm apart, through its 20 mm
# (press_fit_holes.json).
ui_expect_volume "Body Body1 (F2.b0): volume [0-9.]* -> \([0-9.]*\) mm3" \
  "$(awk 'BEGIN { printf "%.6f", 48000 - sqrt(3) / 2 * 4.9 * 4.9 * 20 }')" "a hex press fit"
ui_mark
ui_step "double-click Hole1"               ui_double_click_logged "Timeline Hole1"
ui_expect_new "Editing F3 with Hole" "the press fit opens for editing"
ui_expect_new "tap=press_fit" "as a press fit"
ui_expect_new "press_shape=hex" "a hex"
ui_step "Cancel (Escape)"                  ui_key Escape
ui_expect_new "Command Hole cancelled" "closed unchanged"
ui_stop_app

echo "=== An imported counterdrilled, tapered hole"
ui_start_app --open "$WORK/drilled.mitcad"
ui_step "fit (F6)"                         ui_key F6
ui_step "double-click Hole1"               ui_double_click_logged "Timeline Hole1"
ui_expect_log "Editing F5 with Hole" "the hole opens for editing"
ui_expect_log "Panel Hole choices: hole_preset=__none, placement=sketch, extent=through_all" "at sketch points, through all"
ui_expect_log "type=counterdrill, tap=simple, drill=flat" "a counterdrill with a flat bottom"
ui_expect_log "Hole Counterdrill Diameter: 11 mm" "its counterdrill's diameter"
ui_expect_log "Hole Counterdrill Angle: 90 deg" "its counterdrill's angle"
ui_expect_log "Hole Taper Angle: 2 deg" "its taper"
ui_step "taper 1 degree"                   ui_type_in "Panel Hole input taper" "1"
ui_step "counterdrill angle 60"            ui_type_in "Panel Hole input cd_angle" "60"
ui_expect_log "Hole Counterdrill Angle: 60 = 60 deg" "the angle typed"
ui_expect_log "Preview Hole: ok" "previewed"
ui_step "OK (Enter)"                       ui_key Return
ui_expect_log "Edited F5" "Hole1 edited"
ui_expect_volume "Body Body1 (F2.b0): volume [0-9.]* -> \([0-9.]*\) mm3" \
  "$(awk -v one="$(hole_volume 1 60)" 'BEGIN { printf "%.6f", 48000 - one }')" "still counterdrilled, tapered 1 degree"
grep -q "Recompute failed" "$UI_LOG" && ui_fail "a recompute failed"
ui_stop_app

echo "=== Emboss: a rectangle wrapped onto a rod"
ui_start_app --open "$WORK/emboss.mitcad"
ui_step "fit (F6)"                         ui_key F6
ui_step "emboss (search)"                  ui_command "Emboss"
ui_expect_log "Command Emboss started" "emboss started"
ui_expect_log "Emboss Profiles: 1 profile [profile $RECT of F3]" "the newest profile taken"
ui_step "the face input"                   ui_click_logged "Panel Emboss input face"
ui_step "pick the rod's side"              ui_click_pick "face F2.b0/F2:side(c1)"
ui_expect_log "Emboss Face: 1 face" "the cylindrical face picked"
ui_step "depth 1"                          ui_type_in "Panel Emboss input depth" "1"
ui_expect_log "Preview Emboss: ok" "previewed"
ui_step "OK (Enter)"                       ui_key Return
ui_expect_log "Added emboss (Raise) of 1 profile(s) on a cylindrical face, wrapped, depth 1" "emboss added"
# 36 mm2 wrapped onto radius 10 and raised to 11: 36 * 21 / 20 more.
ui_expect_volume "Body Body1 (F2.b0): volume 9424.778 -> \([0-9.]*\) mm3" 9462.577961 "raised on the rod"

echo "--- Edited to sink"
ui_mark
ui_step "double-click Emboss1"             ui_double_click_logged "Timeline Emboss1"
ui_expect_new "Editing F4 with Emboss" "editing Emboss1"
ui_expect_new "Emboss Face: 1 face" "the face loaded"
ui_step "Sink"                             ui_choose "Panel Emboss input mode" 1
ui_expect_new "Emboss: Raise or Sink = Sink" "sink chosen"
ui_expect_new "Preview Emboss: ok" "previewed"
ui_step "OK (Enter)"                       ui_key Return
ui_expect_new "Edited F4" "Emboss1 edited"
# Sunk to radius 9: 36 * 19 / 20 less than the rod.
ui_expect_volume "Body Body1 (F2.b0): volume [0-9.]* -> \([0-9.]*\) mm3" 9390.577961 "sunk into the rod"
grep -q "Recompute failed" "$UI_LOG" && ui_fail "a recompute failed"
ui_stop_app

echo "=== Emboss: the wrap moved along the axis, around it and turned (mitcad#1259)"
# emboss_tool_at x y z tolerance what: the newest "Preview tool at" (the
# middle of the previewed tool's box in the design) within the tolerance of
# x, y, z in each coordinate.
emboss_tool_at() {
  local at
  at=$(grep "Preview tool at " "$UI_LOG" | tail -1 | sed 's/.*Preview tool at //')
  awk -v at="$at" -v x="$1" -v y="$2" -v z="$3" -v d="$4" 'BEGIN { n = split(at, p, ",")
    exit !(n == 3 && (p[1] - x) ^ 2 <= d * d && (p[2] - y) ^ 2 <= d * d && (p[3] - z) ^ 2 <= d * d) }' ||
    ui_fail "$5: the preview's tool at '$at', not within $4 of $1,$2,$3"
  echo "ok   $5: the preview's tool at $at"
}
ui_start_app --open "$WORK/emboss.mitcad"
ui_step "fit (F6)"                         ui_key F6
ui_step "emboss (search)"                  ui_command "Emboss"
ui_expect_log "Command Emboss started" "emboss started"
ui_expect_log "Emboss Profiles: 1 profile [profile $RECT of F3]" "the newest profile taken"
# The face picked previews at once with the default depth (1 mm): typing 1
# changes nothing, so the mark goes before the pick.
ui_step "the face input"                   ui_click_logged "Panel Emboss input face"
ui_mark
ui_step "pick the rod's side"              ui_click_pick "face F2.b0/F2:side(c1)"
ui_expect_new "Emboss Face: 1 face" "the cylindrical face picked"
# The handles come with the face (the overlay logs its places when they
# change, not again for a click in a field): Along Axis's arrow up the rod,
# counted towards +Z.
ui_expect_new "Manipulator Emboss along_axis at" "Along Axis has an arrow"
ui_expect_new "Arrow direction Emboss along_axis: 0.000,0.000,1.000" "the arrow points up the rod"
ui_expect_new "Manipulator Emboss around_angle at" "Around has a ring"
ui_expect_new "Manipulator Emboss rotation_angle at" "Rotation has a ring"
ui_expect_new "Preview Emboss: ok" "previewed where the sketch puts it"
# The 6 x 6 rectangle wrapped on the +Y side from z = 2 to 8, radius 10 to
# 11: its box's middle (the logged "Preview tool at").
emboss_tool_at 0 10.277 5 0.02 "on the +Y side, z = 2 to 8"
ui_step "depth 1"                          ui_type_in "Panel Emboss input depth" "1"
ui_expect_log "Emboss Depth: 1" "depth 1"

echo "--- The offsets typed: each previews the rectangle where it puts it"
ui_mark
ui_step "Along Axis 10"                    ui_type_in "Panel Emboss input along_axis" "10"
ui_expect_new "Emboss Along Axis: 10" "10 mm typed"
ui_expect_new "Preview Emboss: ok" "previewed 10 mm along the axis"
emboss_tool_at 0 10.277 15 0.02 "10 mm up the rod"
ui_mark
ui_step "Around 90 deg"                    ui_type_in "Panel Emboss input around_angle" "90 deg"
ui_expect_new "Emboss Around: 90 deg" "90 deg typed"
ui_expect_new "Preview Emboss: ok" "previewed a quarter turn around the axis"
emboss_tool_at -10.277 0 15 0.02 "a quarter turn about +Z: on the -X side"
ui_mark
ui_step "Rotation 30 deg"                  ui_type_in "Panel Emboss input rotation_angle" "30 deg"
ui_expect_new "Emboss Rotation: 30 deg" "30 deg typed"
# The rotation ring's knob moved: the handles' places logged again, the
# Along Axis arrow's where the rectangle is now.
ui_expect_new "Manipulator Emboss along_axis at" "the handles logged where they are now"
ui_expect_new "Preview Emboss: ok" "previewed turned on the face"
# Turned 30 deg about its middle: 8.196 across (0.41 rad), so its box's
# middle comes in to -(11 + 10 cos 0.41) / 2 = -10.086; the walls are no
# longer along the axis, so the box may be looser.
emboss_tool_at -10.086 0 15 0.3 "turned on the face about its middle"

echo "--- The Along Axis arrow dragged (from its newest logged place)"
ui_mark
ui_step "drag the arrow up"                ui_drag_from "Manipulator Emboss along_axis" 0 -40
ui_expect_new "Manipulator Emboss along_axis dragged to" "arrow dragged"
ui_expect_new "Preview Emboss:" "previewed where the drag put it"
dragged=$(grep "Emboss Along Axis: " "$UI_LOG" | tail -1 | sed -n 's/.*= \([-0-9.]*\) mm$/\1/p')
awk -v d="$dragged" 'BEGIN { exit !(d != "" && d + 0 != 10) }' ||
  ui_fail "the drag left Along Axis at '$dragged', not moved from 10"
echo "ok   Along Axis dragged to $dragged mm"
# Then typed again, to a value it was not yet (a cached preview would log
# nothing new).
AGAIN=11
awk -v d="$dragged" 'BEGIN { exit !(d + 0 == 11) }' && AGAIN=12
ui_mark
ui_step "Along Axis $AGAIN"                ui_type_in "Panel Emboss input along_axis" "$AGAIN"
ui_expect_new "Preview Emboss: ok" "previewed $AGAIN mm along the axis"
emboss_tool_at -10.086 0 $((5 + AGAIN)) 0.3 "$AGAIN mm up the rod"
ui_step "OK (Enter)"                       ui_key Return
ui_expect_log "Added emboss (Raise) of 1 profile(s) on a cylindrical face, wrapped, depth 1, along axis $AGAIN, around 90 deg, rotation 30 deg" "emboss added with its offsets"
# The same 36 mm2 wrapped and raised to 11, only elsewhere: 36 * 21 / 20 more.
ui_expect_volume "Body Body1 (F2.b0): volume 9424.778 -> \([0-9.]*\) mm3" 9462.577961 "raised on the rod, moved"

echo "--- Edited: the offsets come back"
ui_mark
ui_step "double-click Emboss1"             ui_double_click_logged "Timeline Emboss1"
ui_expect_new "Editing F4 with Emboss" "editing Emboss1"
ui_expect_new "Emboss Along Axis: $AGAIN mm" "Along Axis loaded"
ui_expect_new "Emboss Around: 90 deg" "Around loaded"
ui_expect_new "Emboss Rotation: 30 deg" "Rotation loaded"
ui_step "Esc"                              ui_key Escape
grep -q "Recompute failed" "$UI_LOG" && ui_fail "a recompute failed"
ui_stop_app

echo "=== Emboss: a text projected onto a ball (mitcad#1091)"
ui_start_app --open "$WORK/emboss-ball.mitcad"
ui_step "fit (F6)"                         ui_key F6
ui_step "emboss (search)"                  ui_command "Emboss"
ui_expect_log "Command Emboss started" "emboss started"
ui_expect_log "Emboss Profiles: 1 profile [profile r{t1.g" "a letter of the text taken"
# The newest pick place of another letter (glyph): the taken letter is
# offered too, and a click on it removes it (mitcad#1105 gives a profile
# whose middle does not pick it a place of its own).
TAKEN=$(grep -o "Emboss Profiles: 1 profile \[profile r{t1\.g[0-9]*\." "$UI_LOG" | tail -1 |
  sed 's/.*r{t1\.\(g[0-9]*\)\./\1/')
PLACES=$(grep -n "Pick places:" "$UI_LOG" | tail -1 | cut -d: -f1)
OTHER=$(tail -n +"${PLACES:-1}" "$UI_LOG" | grep -o "Pick profile F3/r{t1\.g[0-9]*\.c[0-9]*}" |
  grep -vF "r{t1.$TAKEN." | tail -1 | sed 's/^Pick //')
[ -n "$TAKEN" ] && [ -n "$OTHER" ] || ui_fail "no pick place logged for a letter other than '$TAKEN'"
echo "ok   another letter can be picked ($OTHER, not $TAKEN)"
ui_step "pick another letter too"          ui_click_pick "$OTHER"
ui_expect_log "Emboss Profiles: 2 profiles" "two letters"
ui_step "the face input"                   ui_click_logged "Panel Emboss input face"
ui_step "pick the ball"                    ui_click_pick "face F1.b0/F1:side0"
ui_expect_log "Emboss Face: 1 face" "the ball's face picked"
ui_mark
ui_step "depth 1.5"                        ui_type_in "Panel Emboss input depth" "1.5"
ui_expect_new "Preview Emboss: ok" "previewed, projected"
ui_step "OK (Enter)"                       ui_key Return
ui_expect_log "Added emboss (Raise) of 2 profile(s) on a face (sphere), projected, depth 1.5" "emboss added"
ui_expect_log "Body Body1 (F1.b0): volume 33510.322 -> " "raised on the ball"
grep -q "Recompute failed" "$UI_LOG" && ui_fail "a recompute failed"
ui_stop_app

echo "=== Thread on a 5 mm hole (mitcad#691)"
BORE_A='F4:side(c1)'
BORE_B='F6:side(c1)'
HOLE_CLASSES="4H | 5G | 5H | 6G | 6H | 7G | 7H"
ui_start_app --open "$WORK/bores.mitcad"
ui_step "fit (F6)"                         ui_key F6

echo "--- Picked in the open command, then another size"
ui_mark
ui_step "thread (search)"                  ui_command "Thread"
ui_expect_new "Panel Thread choices: standard=iso_metric, size=10, designation=M10x1.5, class=6g" \
  "with nothing selected, M10x1.5 6g"
ui_expect_new "Pick face F2.b0/$BORE_A at" "the first hole can be picked"
ui_expect_new "Pick face F2.b0/$BORE_B at" "the second hole can be picked"
ui_mark
ui_step "pick the second hole"             ui_click_pick "face F2.b0/$BORE_B"
ui_expect_new "Thread Faces: 1 face [face $BORE_B of F2.b0" "the hole picked"
ui_expect_new "Panel Thread options class: $HOLE_CLASSES" "only a hole's classes offered"
ui_expect_new "Preview Thread: ok" "M6x1 6H previewed on the hole"
ui_mark
ui_step "Size: two down (8)"               ui_choose "Panel Thread input size" 2
ui_expect_new "Thread: Size = 8" "size 8 chosen"
ui_expect_new "Preview Thread: ok" "M8 previewed, its class still a hole's"
# M8x1.25's minor diameter is far from the 5 mm hole (mitcad#1262): the
# preview says so in its warning and the panel's message, and the thread
# is made all the same.
# The preview logs the model's warning; the panel shows it without the
# face's topological name (mitcad#1334).
M8_ON_BORE="M8x1.25 (Ø8 mm, minor Ø6.647 mm) on face $BORE_B (Ø5 mm): the hole's diameter is 1.647 mm smaller than the thread's minor diameter"
M8_ON_BORE_SHOWN="M8x1.25 (Ø8 mm, minor Ø6.647 mm) on a face (Ø5 mm): the hole's diameter is 1.647 mm smaller than the thread's minor diameter"
ui_expect_new "Preview Thread: ok, warning: $M8_ON_BORE" "the preview warns of the size"
ui_expect_new "Panel Thread message box: warning: $M8_ON_BORE_SHOWN" "the panel's message shows the warning"
ui_focus_main
ui_mark
ui_step "OK (Enter)"                       ui_key Return
ui_expect_new "Added cosmetic thread M8x1.25 6H on 1 face(s)" "the class stayed 6H for the hole"

echo "--- Selected before, Thread from the view's context menu"
ui_step "clear the selection (Esc)"        ui_key Escape
# Thread's pick places are where a click picks the face among faces only:
# outside a command the hole's rim in front of its wall may take that
# click. Fillet takes edges and faces, so its place for the wall is one
# no edge takes. Cancelled.
ui_mark
ui_step "fillet (search)"                  ui_command "Fillet"
ui_expect_new "Pick face F2.b0/$BORE_A at" "the first hole's wall clear of its edges"
ui_step "cancel (Esc)"                     ui_key Escape
ui_expect_new "Command Fillet cancelled" "cancelled"
at=$(ui_pick_at "face F2.b0/$BORE_A")
ui_mark
ui_step "right-click the first hole"       xdotool mousemove $at click 3
ui_expect_new "Selected: 1 face [face $BORE_A of F2.b0" "the hole selected"
ui_expect_new "Context menu: " "the context menu opened"
ui_mark
ui_step "Solid > Thread"                   ui_menu_choose "Solid" "Thread"
ui_expect_new "Command Thread started" "Thread started from the menu"
ui_expect_new "Thread Faces: 1 face [face $BORE_A of F2.b0" "the selected hole is the face"
ui_expect_new "Panel Thread choices: standard=iso_metric, size=6, designation=M6x1, class=6H" \
  "the hole selected before suggests M6x1 6H"
ui_expect_new "Panel Thread options class: $HOLE_CLASSES" "only a hole's classes offered"
ui_expect_new "Preview Thread: ok" "previewed"
ui_mark
ui_step "Modeled"                          ui_click_logged "Panel Thread input modeled"
ui_expect_new "Thread: Modeled = on" "modelled"
ui_expect_new "Preview Thread: ok" "the modelled thread previewed" 120
tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -F "Preview Thread: failed" && ui_fail "the thread was refused"
echo "ok   no class error"
ui_focus_main
ui_mark
ui_step "OK (Enter)"                       ui_key Return
ui_expect_new "Added modeled thread M6x1 6H on 1 face(s)" "M6x1 6H modelled in the 5 mm hole" 60
grep -q "Recompute failed" "$UI_LOG" && ui_fail "a recompute failed"
ui_stop_app

echo "=== Custom thread (mitcad#893)"
# Its profile in every section through the axis is a single-start thread's
# of the same pitch, so two starts of 10 x 1.5 leave the rod with the
# modelled M10x1.5's volume (below); the geometry tests check the lead.
ui_start_app --open "$WORK/rod.mitcad"
ui_step "fit (F6)"                         ui_key F6
ui_mark
ui_step "thread (search)"                  ui_command "Thread"
ui_step "pick the rod's side"              ui_click_pick "face F2.b0/F2:side(c1)"
ui_expect_new "Thread Faces: 1 face" "cylinder picked"
ui_expect_new "Preview Thread: ok" "the suggested size previewed"
ui_mark
ui_step "Thread Type: Custom (the last)"   ui_choose "Panel Thread input standard" 8
ui_expect_new "Thread: Thread Type = Custom" "a custom thread"
ui_step "major diameter 10"                ui_type_in "Panel Thread input thread_major" "10"
ui_step "pitch 1.5"                        ui_type_in "Panel Thread input thread_pitch" "1.5"
ui_mark
ui_step "Modeled"                          ui_click_logged "Panel Thread input modeled"
ui_expect_new "Thread: Modeled = on" "modelled"
ui_step "Starts 2"                         ui_type_in "Panel Thread input starts" "2"
# A new modelled thread starts with the printed-fit clearances (radial 0.1,
# flank 0.1 capped at 0.0682 for this pitch: 1198.223 mm3 left); without
# them it is the plain profile of thread_modeled.
ui_step "radial clearance 0"               ui_type_in "Panel Thread input radial_clearance" "0"
ui_step "flank clearance 0"                ui_type_in "Panel Thread input flank_clearance" "0"
ui_expect_new "Preview Thread: ok" "the two-start thread previewed" 120
tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -F "Preview Thread: failed" && ui_fail "the custom thread was refused"
ui_focus_main
ui_mark
ui_step "OK (Enter)"                       ui_key Return
ui_expect_new "Added modeled thread custom 10x1.5, 2 starts on 1 face(s)" "custom 10 x 1.5 on two starts, modelled" 60
ui_expect_volume "Body Body1 (F2.b0): volume 1570.796 -> \([0-9.]*\) mm3" 1302.830611500115 \
  "two starts of the M10x1.5 profile: the single-start thread's volume (thread_modeled)" 1e-3
grep -q "Recompute failed" "$UI_LOG" && ui_fail "a recompute failed"
ui_stop_app

echo "=== Thread, primitives, New Component"
ui_start_app --open "$WORK/rod.mitcad"
ui_step "fit (F6)"                         ui_key F6
ui_step "thread (search)"                  ui_command "Thread"
ui_step "pick the rod's side"              ui_click_pick "face F2.b0/F2:side(c1)"
ui_expect_log "Thread Faces: 1 face" "cylinder picked"
ui_expect_log "Preview Thread: ok" "previewed"
ui_step "OK (Enter)"                       ui_key Return
ui_expect_log "Added cosmetic thread M10x1.5 6g on 1 face(s)" "the suggested size, cosmetic"
ui_expect_log "Cosmetic threads shown: 1" "the cosmetic thread drawn as rings"
ui_step "double-click Thread1"             ui_double_click_logged "Timeline Thread1"
ui_expect_log "Editing F3 with Thread" "editing Thread1"
ui_mark
ui_step "Modeled"                          ui_click_logged "Panel Thread input modeled"
ui_expect_new "Thread: Modeled = on" "modelled"
ui_expect_new "Preview Thread: ok" "the groove previewed" 120
ui_step "OK (Enter)"                       ui_key Return
ui_expect_new "Edited F3" "Thread1 edited" 60
ui_expect_new "Body Body1 (F2.b0): volume 1570.796 ->" "the rod measured" 60
ui_expect_volume "Body Body1 (F2.b0): volume 1570.796 -> \([0-9.]*\) mm3" 1302.830611500115 \
  "the groove cut in (thread_modeled)" 1e-3
[ "$(grep -o 'Cosmetic threads shown: [0-9]*' "$UI_LOG" | tail -1)" = "Cosmetic threads shown: 0" ] ||
  ui_fail "a modelled thread is drawn as rings"
echo "ok   a modelled thread has no rings"

echo "--- Extra clearance (thread_clearance in f1_thread.json, mitcad#195)"
ui_mark
ui_step "double-click Thread1"             ui_double_click_logged "Timeline Thread1"
ui_expect_new "Editing F3 with Thread" "editing Thread1 again"
ui_step "radial clearance 0.2"           ui_type_in "Panel Thread input radial_clearance" "0.2"
ui_step "flank clearance 0.05"             ui_type_in "Panel Thread input flank_clearance" "0.05"
ui_expect_new "Preview Thread: ok" "the loosened thread previewed" 120
ui_step "OK (Enter)"                       ui_key Return
ui_expect_new "Edited F3" "Thread1 edited with clearance" 60
ui_expect_volume "Body Body1 (F2.b0): volume 130[0-9.]* -> \([0-9.]*\) mm3" 1156.647335933055 \
  "the profile moved in and its flanks relieved (thread_clearance)" 1e-3

echo "--- End chamfers (thread_chamfer in f1_thread.json, mitcad#304)"
ui_double_click_expect "Timeline Thread1" "Editing F3 with Thread" "editing Thread1 for its chamfers"
ui_step "Chamfer Ends"                     ui_click_logged "Panel Thread input chamfer"
ui_expect_new "Thread: Chamfer Ends = on" "chamfered"
ui_expect_new "Preview Thread: ok" "the chamfered thread previewed" 120
ui_step "OK (Enter)"                       ui_key Return
ui_expect_new "Edited F3" "Thread1 edited with end chamfers" 60
ui_expect_volume "Body Body1 (F2.b0): volume 115[0-9.]* -> \([0-9.]*\) mm3" 1150.6351332522352 \
  "both free ends chamfered to the size's default (thread_chamfer)" 1e-3
ui_double_click_expect "Timeline Thread1" "Editing F3 with Thread" "editing Thread1: the chamfer loaded"
ui_step "Chamfer Size: Custom"             ui_choose "Panel Thread input chamfer_size" 1
ui_expect_new "Thread: Chamfer Size = Custom" "a size of its own"
ui_expect_new "Thread Chamfer Diameter: 8.226 mm" "starting at the size's default (M10x1.5: 8.376 - 0.15)"
ui_expect_new "Thread Chamfer Angle: 45°" "and 45 degrees"
ui_step "cancel (Escape)"                  ui_key Escape

# primitive name volume body plane: placed with a click on an origin plane
# (on xy, xz, yz: away from each other) or a face.
primitive() {
  ui_step "$1 (search)"                    ui_command "$1"
  ui_expect_log "Command $1 started" "$1 started"
  case $4 in
    xy|xz|yz) ui_show_origin # in the view as its light bulb shows it (mitcad#1030)
              ui_step "click $4"           ui_click_logged "Datum $4"
              ui_expect_log "$1 Place On: 1 plane [plane $4]" "$4 picked" ;;
    *)        ui_step "click the face"     ui_click_pick "$4"
              ui_expect_log "$1 Place On: 1 face" "face picked" ;;
  esac
  ui_expect_log "Preview $1: ok" "$1 previewed"
  ui_step "OK (Enter)"                     ui_key Return
  ui_expect_volume "New body $3 ([A-Z0-9]*.b0): volume \([0-9.]*\) mm3" "$2" "$1"
}
primitive "Box" 6000 Body2 xy
primitive "Cylinder" "$(awk 'BEGIN { printf "%.6f", 3.14159265358979 * 100 * 30 }')" Body3 xz
primitive "Sphere" "$(awk 'BEGIN { printf "%.6f", 3.14159265358979 * 30^3 / 6 }')" Body4 yz
ui_step "fit (F6)"                         ui_key F6
primitive "Torus" "$(awk 'BEGIN { printf "%.6f", 2 * 3.14159265358979^2 * 20 * 25 }')" Body5 \
  "face F4.b0/F4:"

ui_step "new component (search)"           ui_command "New Component"
ui_step "name it Bracket"                  ui_type_in "Panel New Component input name" "Bracket"
ui_step "OK (Enter)"                       ui_key Return
# The root has modelled bodies: asked first (mitcad#171, ui-hybrid-test.sh).
ui_expect_log "Hybrid assembly question: Root has" "asked about a hybrid assembly"
ui_focus_dialog '^Hybrid Assembly$'
ui_step "continue as is (Alt+O)"           ui_key alt+o
ui_focus_main
ui_expect_log "New component Bracket" "component made"
ui_expect_log "Browser Root/Bracket:1 at" "the browser shows it"

grep -q "Recompute failed" "$UI_LOG" && ui_fail "a recompute failed"
ui_finish "UI create test"
