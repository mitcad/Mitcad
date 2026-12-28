#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands
# check-all sources: core/model/src/features/sweep.rs
# check-all sources: core/model/src/features/pipe.rs
# check-all sources: core/model/src/features/rib.rs geometry/src/rib.cpp
# check-all sources: core/model/src/features/coil.rs
# Sweep, Pipe, Loft, Coil, Rib and Web (U4) through the real UI, with the
# volumes the model reports (tools/cli/tests/f3_*.json):
#   - Sweep: a 10 mm circle on YZ along a 75 mm line through it, 50 mm
#     on one side and 25 on the other: the profile lies inside the path, so
#     the panel shows Distance 2 (mitcad#795) and the whole path makes a
#     75 mm cylinder (saved as `full`); edited to Distance 2 = 0 and
#     Distance 1 = 0.5: half of the 25 mm beyond the profile, saved as
#     `partial` with `fraction2` 0, and opened again with those values.
#   - Pipe: hollow, 10 mm with a 1 mm wall along a 50 mm line, its
#     Corners row hidden there; shown along the sides of a square
#     (mitcad#1448), that pipe cancelled.
#   - Loft: a 40 mm square up to a 20 mm one 30 mm above with a Direction
#     start condition, edited to weight 2 (the plain frustum:
#     tools/cli/tests/f3_loft.json; through a rail:
#     tools/ui-loft-rail-intersect-test.sh).
#   - Coil: 3 turns of pitch 10 round a 40 mm diameter, placed by a click;
#     edited (mitcad#3361): its flat-end inputs hidden for Spiral, a Flat
#     Start and a Start Transition of 90 deg typed in the panel give 3.5
#     turns' volume, saved in its `start` and shown again on an edit.
#   - Rib and Web on the bracket of ui_rib (the Rib panel with Extend Ends,
#     End Offset and Direction, mitcad#1746; the Web panel with Extend
#     Ends, mitcad#1968); then a 2 mm square swept
#     along a line on the base's top with that face as its guide surface
#     (mitcad#157); its profile at the start of the path, Distance 2 stays
#     hidden.
# The Helix command has a test of its own, tools/ui-helix-test.sh.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sweep-test.sh [screenshot.png]
# check-all sources: tools/cli

source "$(dirname "$0")/ui-test-lib.sh"

SHOT=${1:-}
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
WORK=$(mktemp -d /tmp/mitcad-ui-sweep.XXXXXX)
trap 'ui_cleanup; rm -rf "$WORK"' EXIT
RECT='r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}'
# expect_file file 'python expression of doc' expected what
expect_file() {
  local actual
  actual=$(python3 -c 'import json, sys; doc = json.load(open(sys.argv[1])); print(eval(sys.argv[2]))' \
    "$1" "$2") || ui_fail "$4: cannot read $1"
  [ "$actual" = "$3" ] || ui_fail "$4: $2 is '$actual', expected '$3'"
  echo "ok   $4"
}
PI=3.14159265358979
# expect_row COMMAND INPUT shown|hidden description: the panel row INPUT as
# the panel laid it out last ("Panel <command> input <id> at x,y", with
# " (hidden)" when hidden).
expect_row() {
  local line=""
  for _ in $(seq 1 30); do
    line=$(grep -F "Panel $1 input $2 at " "$UI_LOG" | tail -1)
    if [ "$3" = hidden ]; then
      [[ $line == *"(hidden)" ]] && { echo "ok   $4"; return; }
    else
      [ -n "$line" ] && [[ $line != *"(hidden)" ]] && { echo "ok   $4"; return; }
    fi
    sleep 0.2
  done
  ui_fail "$4: Panel $1 input $2 is not $3 (${line:-never laid out})"
}

# Sketch1 (F1): the path, (0, 0)-(50, 0) (c1) and (-25, 0)-(0, 0) (c4)
# joined to it, so that the circle lies inside it; Sketch2 (F2) on YZ: a 10 mm
# circle; Sketch3 (F3): the pipe's path (0, 100)-(50, 100); Sketch4 (F4): a
# 40 mm square at (100, 0); Plane1 (F5) 30 mm up; Sketch5 (F6) on it: a 20
# mm square at (110, 10).
cat > "$WORK/sweeps.json" << EOF
[
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_line", "sketch": "F1", "start": [0, 0], "end": [50, 0]},
  {"cmd": "sketch.add_line", "sketch": "F1", "start": [-25, 0], "end": [0, 0]},
  {"cmd": "sketch.create", "plane": "yz"},
  {"cmd": "sketch.add_circle", "sketch": "F2", "center": [0, 0], "diameter": 10},
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_line", "sketch": "F3", "start": [0, 100], "end": [50, 100]},
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_rectangle", "sketch": "F4", "corner": [100, 0], "width": 40, "height": 40},
  {"cmd": "add_feature", "def": {"type": "construction_plane", "definition": {"type": "offset", "plane": "xy", "distance": 30}}},
  {"cmd": "sketch.create", "plane": "F5"},
  {"cmd": "sketch.add_rectangle", "sketch": "F6", "corner": [110, 10], "width": 20, "height": 20}
]
EOF
# The bracket of ui_rib (tools/cli/tests/f3_rib_web.json): a 60 x 40 x 5
# base and a 5 x 40 x 40 plate, 20000 mm3 (Body1 F2.b0); Plane1 (F5) y = 20
# with the rib's line (Sketch3 F6, c1); Plane2 (F7) z = 5 with the webs'
# lines (Sketch4 F8, c1 and c4) and a line along the base's top at y = 10
# (Sketch5 F9, c1); Plane3 (F10) x = 10 with a 2 mm square on the base's
# top at y = 10 (Sketch6 F11).
cat > "$WORK/bracket.json" << EOF
[
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 60, "height": 40},
  {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": "$RECT"}],
    "extent": {"type": "distance", "distance": 5}, "operation": "new_body"}},
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_rectangle", "sketch": "F3", "corner": [0, 0], "width": 5, "height": 40},
  {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F3", "region": "$RECT"}],
    "start": {"type": "offset", "offset": 5}, "extent": {"type": "distance", "distance": 40},
    "operation": "join", "participants": ["F2.b0"]}},
  {"cmd": "add_feature", "def": {"type": "construction_plane", "definition": {"type": "offset", "plane": "xz", "distance": 20}}},
  {"cmd": "sketch.create", "plane": "F5"},
  {"cmd": "sketch.add_line", "sketch": "F6", "start": [5, -35], "end": [35, -5]},
  {"cmd": "add_feature", "def": {"type": "construction_plane", "definition": {"type": "offset", "plane": "xy", "distance": 5}}},
  {"cmd": "sketch.create", "plane": "F7"},
  {"cmd": "sketch.add_line", "sketch": "F8", "start": [15, 32], "end": [55, 32]},
  {"cmd": "sketch.add_line", "sketch": "F8", "start": [45, 25], "end": [45, 39]},
  {"cmd": "sketch.create", "plane": "F7"},
  {"cmd": "sketch.add_line", "sketch": "F9", "start": [10, 10], "end": [50, 10]},
  {"cmd": "add_feature", "def": {"type": "construction_plane", "definition": {"type": "offset", "plane": "yz", "distance": 10}}},
  {"cmd": "sketch.create", "plane": "F10"},
  {"cmd": "sketch.add_rectangle", "sketch": "F11", "corner": [-7, 9], "width": 2, "height": 2}
]
EOF
for model in sweeps bracket; do
  "$CLI" run "$WORK/$model.json" --save "$WORK/$model.mitcad" > "$WORK/cli.log" 2>&1 ||
    { cat "$WORK/cli.log"; ui_fail "mitcad-cli $model"; }
done

ui_start_display

echo "=== Sweep, Pipe, Loft, Coil"
ui_start_app --open "$WORK/sweeps.mitcad"
ui_step "fit (F6)"                         ui_key F6

echo "--- Sweep: the circle along the line through it"
ui_mark
ui_step "sweep (search)"                   ui_command "Sweep"
ui_expect_new "Panel Sweep input fraction at" "the panel laid out"
expect_row Sweep fraction shown "Distance 1 shown at once (no Full / Partial choice, mitcad#795)"
expect_row Sweep fraction2 hidden "Distance 2 hidden while the path is not known"
ui_step "the profiles input"               ui_click_logged "Panel Sweep input profiles"
ui_step "take the newest profile away"     ui_click_pick "profile F6/"
ui_step "pick the circle"                  ui_click_pick "profile F2/"
ui_expect_log "Sweep Profiles: 1 profile [profile r{c1} of F2]" "circle picked"
ui_step "the path input"                   ui_click_logged "Panel Sweep input path"
ui_step "pick the line"                    ui_click_logged "Sketch entity F1/c1"
ui_expect_log "Sweep Path: 1 sketch curve [sketch curve c1 of F1]" "path picked"
ui_expect_new "Sweep: the profile lies inside an open path; Distance 2 shown" \
  "the preview finds the profile inside the chained path"
ui_expect_log "Preview Sweep: ok" "previewed"
ui_sync
expect_row Sweep fraction2 shown "Distance 2 shown"
ui_step "OK (Enter)"                       ui_key Return
ui_expect_log "Added sweep (New Body) along 1 curve(s)" "sweep added"
ui_expect_volume "New body Body1 (F7.b0): volume \([0-9.]*\) mm3" \
  "$(awk -v pi=$PI 'BEGIN { printf "%.6f", pi * 25 * 75 }')" "cylinder along the whole path, both ways" 1e-4
ui_mark
ui_key ctrl+s
ui_expect_new "Saved $WORK/sweeps.mitcad" "saved"
# (A full extent is the default, which the file leaves out.)
expect_file "$WORK/sweeps.mitcad" \
  '[f.get("extent", {"type": "full"})["type"] for f in doc["features"] if f["type"] == "sweep"]' \
  "['full']" "1 / 1 saved as full"

echo "--- Sweep1 edited: nothing before the profile, half of the part beyond it"
ui_mark
ui_step "double-click Sweep1"              ui_double_click_logged "Timeline Sweep1"
ui_expect_new "Editing F7 with Sweep" "editing Sweep1"
ui_expect_new "Sweep: the profile lies inside an open path; Distance 2 shown" "Distance 2 shown again"
ui_expect_new "Preview Sweep: ok" "previewed as it is"
ui_sync
expect_row Sweep fraction2 shown "Distance 2 shown for the edit"
ui_step "Distance 2: 0"                    ui_type_in "Panel Sweep input fraction2" "0"
ui_expect_new "Sweep Distance 2: 0 = 0" "nothing before the profile"
ui_step "Distance 1: half"                 ui_type_in "Panel Sweep input fraction" "0.5"
ui_expect_new "Sweep Distance 1: 0.5 = 0.5" "half of the part beyond it"
ui_expect_new "Preview Sweep: ok" "previewed"
ui_step "OK (Enter)"                       ui_key Return
ui_expect_log "Edited F7" "Sweep1 edited"
ui_expect_volume "Body Body1 (F7.b0): volume [0-9.]* -> \([0-9.]*\) mm3" \
  "$(awk -v pi=$PI 'BEGIN { printf "%.6f", pi * 25 * 12.5 }')" "12.5 mm of the cylinder" 1e-4
ui_mark
ui_key ctrl+s
ui_expect_new "Saved $WORK/sweeps.mitcad" "saved"
expect_file "$WORK/sweeps.mitcad" \
  '[(f["extent"]["type"], [p["value"] for p in doc["parameters"] if p["name"] in (f["extent"]["fraction"], f["extent"]["fraction2"])]) for f in doc["features"] if f["type"] == "sweep"]' \
  "[('partial', [0.5, 0.0])]" "saved as partial, fraction 0.5 and fraction2 0"

echo "--- Sweep1 opens with its distances"
ui_mark
ui_step "double-click Sweep1"              ui_double_click_logged "Timeline Sweep1"
ui_expect_new "Editing F7 with Sweep" "editing Sweep1"
ui_expect_new "Sweep Distance 1: 0.5" "Distance 1 is 0.5"
ui_expect_new "Sweep Distance 2: 0" "Distance 2 is 0"
ui_expect_new "Preview Sweep: ok" "previewed as it is"
ui_sync
expect_row Sweep fraction2 shown "Distance 2 shown"
ui_step "cancel (Esc)"                     ui_key Escape
ui_expect_new "Command Sweep cancelled" "nothing changed"

echo "--- Pipe: hollow along the second line"
ui_step "pipe (search)"                    ui_command "Pipe"
ui_step "pick the line"                    ui_click_logged "Sketch entity F3/c1"
ui_expect_log "Pipe Path: 1 sketch curve [sketch curve c1 of F3]" "path picked"
ui_step "size 10"                          ui_type_in "Panel Pipe input size" "10"
ui_step "hollow"                           ui_click_logged "Panel Pipe input hollow"
ui_expect_log "Pipe: Hollow = on" "hollow"
ui_expect_log "Preview Pipe: ok" "previewed"
ui_expect_log "Pipe: the path has 0 sharp corners; Corners hidden" "no corners along a line"
ui_sync
expect_row Pipe corners hidden "Corners hidden along a straight line"
ui_step "OK (Enter)"                       ui_key Return
ui_expect_volume "New body Body2 (F8.b0): volume \([0-9.]*\) mm3" 1413.7166941154069 "hollow pipe"

echo "--- Pipe: Corners shown along the square's sides (mitcad#1448)"
ui_step "pipe (search)"                    ui_command "Pipe"
ui_step "pick a side of the square"        ui_click_logged "Sketch entity F4/c1"
ui_expect_log "Pipe: the path has 4 sharp corners; Corners shown" "four corners round the square"
ui_sync
expect_row Pipe corners shown "Corners shown"
ui_mark
ui_step "cancel (Esc)"                     ui_key Escape
ui_expect_new "Command Pipe cancelled" "nothing added"

echo "--- Loft: the two squares in order, taking off along the lower one's normal"
ui_step "loft (search)"                    ui_command "Loft"
ui_step "the lower square"                 ui_click_pick "profile F4/"
ui_step "the upper square"                 ui_click_pick "profile F6/"
ui_expect_log "Loft Profiles: 2 profiles [profile $RECT of F4; profile $RECT of F6]" "two sections in order"
ui_mark
ui_step "Direction at the start"           ui_choose "Panel Loft input start_condition" 1
ui_expect_log "Loft: Start Condition = Direction" "direction chosen"
ui_expect_log "Panel Loft input start_weight at" "its weight shown"
ui_expect_new "Preview Loft: ok" "previewed"
ui_step "OK (Enter)"                       ui_key Return
ui_expect_new "Added loft (New Body) through 2 sections" "loft added"
# The half width 20 - 10 t^2 over the 30 mm: 4 * 8600.
ui_expect_volume "New body Body3 (F9.b0): volume \([0-9.]*\) mm3" 34400 "taking off along the normal" 1e-5

echo "--- Loft1 edited: its condition loads; weight 2"
# A feature just added reaches the timeline after the commit's display
# update, which the OK step's sync need not wait for (the panel answers it
# while it is busy): its row's place is waited for before the double-click
# (mitcad#3556).
ui_expect_log "Timeline Loft1 at" "Loft1 on the timeline"
ui_step "double-click Loft1"               ui_double_click_logged "Timeline Loft1"
ui_expect_log "Editing F9 with Loft" "editing Loft1"
ui_expect_log "Panel Loft choices: start_condition=direction" "the condition loaded"
ui_mark
ui_step "weight 2"                         ui_type_in "Panel Loft input start_weight" "2"
ui_expect_log "Loft Takeoff Weight: 2 = 2" "weight 2"
ui_expect_new "Preview Loft: ok" "previewed"
ui_step "OK (Enter)"                       ui_key Return
ui_expect_log "Edited F9" "Loft1 edited"
# z'(0) = 60 and z'(1) = |c| / 2 at the corners, |c| = sqrt(1100) (Mitcad's
# rule above weight 1), the same half width:
# 40800 - 1280 sqrt(1100) / 21.
ui_expect_volume "Body Body3 (F9.b0): volume [0-9.]* -> \([0-9.]*\) mm3" 38778.43822302147 "a longer takeoff" 1e-5

echo "--- Coil: placed with a click on XY"
ui_step "coil (search)"                    ui_command "Coil"
ui_show_origin
ui_step "click XY"                         ui_click_logged "Datum xy"
ui_expect_log "Coil Place On: 1 plane [plane xy]" "XY picked"
ui_expect_log "Place Coil: face plane xy, " "the centre where the click was, from the origin axes"
ui_step "Revolution and Pitch"             ui_choose "Panel Coil input type" 1
ui_expect_log "Preview Coil: ok" "previewed"
ui_step "OK (Enter)"                       ui_key Return
ui_expect_log "Added coil (New Body), diameter 40" "coil added"
# ui_coil: pi 2^2 * 3 * 2 pi 20 (the section in the plane through the axis).
ui_expect_volume "New body Body4 (F10.b0): volume \([0-9.]*\) mm3" 4737.410096881198 "coil" 1e-5

echo "--- Coil's flat ends (mitcad#3361): a flat start typed in the panel"
ui_expect_log "Timeline Coil1 at" "Coil1 on the timeline"
ui_mark
ui_step "double-click Coil1"               ui_double_click_logged "Timeline Coil1"
ui_expect_new "Editing F10 with Coil" "editing Coil1"
expect_row Coil flat_start shown "Flat Start shown for a helical coil"
# The drop-down moves from the entry chosen: Revolution and Pitch is the
# second of four, Spiral the last.
ui_mark
ui_step "Spiral"                           ui_choose "Panel Coil input type" 2
ui_expect_new "Coil: Type = Spiral" "Spiral chosen"
expect_row Coil flat_start hidden "Flat Start hidden for a spiral"
expect_row Coil flat_end hidden "Flat End hidden for a spiral"
ui_mark
ui_step "Revolution and Pitch again"       ui_choose "Panel Coil input type" -2
ui_expect_new "Coil: Type = Revolution and Pitch" "Revolution and Pitch chosen again"
expect_row Coil flat_start shown "Flat Start shown again"
ui_step "flat start 90"                    ui_type_in "Panel Coil input flat_start" "90"
ui_expect_new "Coil Flat Start: 90 = 90 deg" "the flat start typed"
ui_step "start transition 90"              ui_type_in "Panel Coil input start_transition" "90"
ui_expect_new "Coil Start Transition: 90 = 90 deg" "the start transition typed"
ui_expect_new "Preview Coil: ok" "previewed with the flat start"
ui_step "OK (Enter)"                       ui_key Return
ui_expect_new "Edited F10" "Coil1 edited"
# 3 turns and 90 + 90 deg of start: 3.5 turns, pi 2^2 * 3.5 * 2 pi 20.
ui_expect_volume "Body Body4 (F10.b0): volume [0-9.]* -> \([0-9.]*\) mm3" 5526.978464610041 \
  "3.5 turns with the flat start" 1e-5
ui_mark
ui_key ctrl+s
ui_expect_new "Saved $WORK/sweeps.mitcad" "saved"
expect_file "$WORK/sweeps.mitcad" \
  '[[next(p["expression"].split()[0] for p in doc["parameters"] if p["name"] == f["start"][k]) for k in ("flat_angle", "transition_angle")] + [("end" in f)] for f in doc["features"] if f["type"] == "coil"]' \
  "[['90', '90', False]]" "the start saved, no end"
ui_mark
ui_step "double-click Coil1"               ui_double_click_logged "Timeline Coil1"
ui_expect_new "Editing F10 with Coil" "editing Coil1 again"
ui_expect_new "Coil Flat Start: 90 deg" "its flat start back"
ui_expect_new "Coil Start Transition: 90 deg" "its start transition back"
ui_step "cancel (Escape)"                  ui_key Escape
[ -n "$SHOT" ] && ui_capture "$SHOT"
grep -q "Recompute failed" "$UI_LOG" && ui_fail "a recompute failed"
ui_stop_app

echo "=== Rib and Web on the bracket"
ui_start_app --open "$WORK/bracket.mitcad"
ui_step "fit (F6)"                         ui_key F6
ui_step "rib (search)"                     ui_command "Rib"
ui_step "pick the rib's line"              ui_click_logged "Sketch entity F6/c1"
ui_expect_log "Rib Curves: 1 sketch curve [sketch curve c1 of F6]" "line picked"
ui_step "thickness 4"                      ui_type_in "Panel Rib input thickness" "4"
ui_expect_log "Preview Rib: ok" "previewed"
# Extend Ends (mitcad#1746), on for a new rib, and End Offset with it; the
# line's ends lie on the bracket's faces already, so the volume is the same.
ui_sync
expect_row Rib extend_ends shown "Extend Ends shown"
expect_row Rib end_offset shown "End Offset shown while Extend Ends is on"
expect_row Rib direction shown "Direction shown (Perpendicular to Chord)"
expect_row Rib direction_line hidden "Direction Line hidden until Along Line"
ui_step "OK (Enter)"                       ui_key Return
ui_expect_log "Added rib on 1 curve(s), thickness 4" "rib added"
ui_expect_volume "Body Body1 (F2.b0): volume 20000.000 -> \([0-9.]*\) mm3" 21800 "a triangle 4 thick more"

ui_step "web (search)"                     ui_command "Web"
ui_step "pick the first line"              ui_click_logged "Sketch entity F8/c1"
ui_step "pick the second line"             ui_click_logged "Sketch entity F8/c4"
ui_expect_log "Web Curves: 2 sketch curves" "two lines picked"
ui_step "Depth"                            ui_choose "Panel Web input depth_type" 1
ui_expect_log "Preview Web: ok" "previewed"
# Extend Ends (mitcad#1968), on for a new web, and End Offset with it.
ui_sync
expect_row Web extend_ends shown "Extend Ends shown"
expect_row Web end_offset shown "End Offset shown while Extend Ends is on"
ui_step "OK (Enter)"                       ui_key Return
# The lines' free ends continued: the long line's start reaches the plate
# (x = 5), 10 x 2 x 10 more; its other end and the short line's meet
# nothing and stay as drawn.
ui_expect_volume "Body Body1 (F2.b0): volume 21800.000 -> \([0-9.]*\) mm3" 23040 "webs 2 thick, 10 deep, one reaching the plate"

echo "--- Sweep along a guide surface: the 2 mm square along the base's top"
ui_mark
ui_step "sweep (search)"                   ui_command "Sweep"
ui_step "Path + Guide Surface"             ui_choose "Panel Sweep input type" 2
ui_expect_new "Sweep: Type = Path + Guide Surface" "guide surface type"
ui_expect_log "Sweep Profiles: 1 profile [profile $RECT of F11]" "the newest profile, the square"
ui_step "the path input"                   ui_click_logged "Panel Sweep input path"
ui_step "pick the line on the top"         ui_click_logged "Sketch entity F9/c1"
ui_expect_log "Sweep Path: 1 sketch curve [sketch curve c1 of F9]" "path picked"
ui_step "the guide surface input"          ui_click_logged "Panel Sweep input surfaces"
ui_step "pick the base's top face"         ui_click_pick "face F2.b0/F2:end("
ui_expect_log "Sweep Guide Surface: 1 face" "guide surface picked"
ui_expect_log "Preview Sweep: ok" "previewed"
ui_expect_new "Sweep: the profile lies at the start of an open path; Distance 2 hidden" \
  "the profile at the start of the path"
ui_sync
expect_row Sweep fraction shown "Distance 1 shown"
expect_row Sweep fraction2 hidden "Distance 2 hidden: nothing lies before the profile"
ui_step "OK (Enter)"                       ui_key Return
ui_expect_log "Added sweep (New Body) along 1 curve(s)" "sweep added"
ui_expect_volume "New body Body2 (F14.b0): volume \([0-9.]*\) mm3" 160 "the square along 40 mm" 1e-5
ui_expect_log "Timeline Sweep1 at" "Sweep1 on the timeline"
ui_mark
ui_step "double-click Sweep1"              ui_double_click_logged "Timeline Sweep1"
ui_expect_new "Panel Sweep choices: type=surface" "opens with its guide surface"
ui_step "cancel (Esc)"                     ui_key Escape
ui_expect_new "Command Sweep cancelled" "nothing changed"
grep -q "Recompute failed" "$UI_LOG" && ui_fail "a recompute failed"
ui_finish "UI sweep test"
