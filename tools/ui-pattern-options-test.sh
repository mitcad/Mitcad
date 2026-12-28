#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands app/framework/CommandPanel.cpp app/framework/CommandSession.cpp
# check-all sources: core/model/src/features/pattern.rs tools/cli
# The patterns' Direction Type and Distance Type (mitcad#545) through the
# real UI, as tools/ui-windows-pattern-options-test.ps1 does in the Windows
# VM, on a 10 mm cube with its corner at (20, 20, 0) (Body1, F2.b0; its
# centre (25, 25, 5)) and a 6 mm hole cut 4 mm deep into its top
# (Extrude2, F4; its wall F4:side(c1) on F2.b0):
#   - the Pattern Type from the selection made before the command
#     (mitcad#1290): the hole's wall selected in the view starts
#     Rectangular Pattern and Circular Pattern, the hole's Extrude2
#     selected in the timeline starts Pattern on Path and Mirror, with
#     Pattern Type Features and the cut in Objects. Each command once: the
#     four share one hook and one Features input, and the Windows test
#     starts each of them from both selections;
#   - Rectangular Pattern from Body1 selected in the browser: Pattern Type
#     Bodies, the defaults (spacing, one direction); Distance Type Extent
#     (the length rows say Extent), direction 1 along X Symmetric (Flip
#     hidden), 3 over 40 mm; direction 2 along Y, 3 over 100 mm; the added
#     line carries the options;
#   - Circular Pattern about Z, 3 in 90 degrees, Symmetric;
#   - saved; mitcad-cli reads the stored definitions and the copies'
#     centres; opened again, the panels show the stored options.
# One design and two starts of the app, and the commands started by keys of
# the test's own: a name typed into the command search takes about a second,
# and the search is not what this test checks (mitcad#7475).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-pattern-options-test.sh [screenshot.png]

source "$(dirname "$0")/ui-test-lib.sh"

SHOT=${1:-}
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
WORK=$(mktemp -d /tmp/mitcad-ui-pattern-options.XXXXXX)
trap 'ui_cleanup; rm -rf "$WORK"' EXIT

# Sketch1 (F1), Extrude1 (F2): the cube, Body1; Sketch2 (F3), Extrude2
# (F4): the hole, from z 6 up through the top. Its wall's pick place is the
# middle of the face: in the fitted view 3 mm of the wall show there below
# the rim, so the middle has to lie less deep than that. 4 mm of depth put
# it at 2 mm; in a hole through the whole cube it lies at 5 mm, out of
# sight, and the wall gets no pick place.
cat > "$WORK/cube.json" << 'EOF'
[
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [20, 20], "width": 10, "height": 10},
  {"cmd": "add_feature", "def": {"type": "extrude",
    "profiles": [{"sketch": "F1", "region": "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}"}],
    "extent": {"type": "distance", "distance": 10}, "operation": "new_body"}},
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_circle", "sketch": "F3", "center": [25, 25], "diameter": 6},
  {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F3", "region": "r{c1}"}],
    "start": {"type": "offset", "offset": 6}, "extent": {"type": "distance", "distance": 10},
    "operation": "cut", "participants": ["F2.b0"]}}
]
EOF
"$CLI" run "$WORK/cube.json" --save "$WORK/cube.mitcad" > "$WORK/cli.log" 2>&1 ||
  { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; }
BORE='F4:side(c1)'

# expect_hidden "Panel <command> input <id>" description: the input's last
# logged place says it is hidden.
expect_hidden() {
  for _ in $(seq 1 30); do
    grep -F "$1 at " "$UI_LOG" | tail -1 | grep -q '(hidden)$' && { echo "ok   $2"; return; }
    sleep 0.2
  done
  ui_fail "$2: the last place of '$1' is not hidden"
}

# show_axes description: the view zoomed out about the cube, a wheel step
# at a time, until the origin axes' pick places lie in the view (30 px in
# from its edges), as tools/ui-windows-pattern-options-test.ps1 does. The
# view fitted to the 10 mm cube at (20, 20, 0) shows the origin's axes
# beyond the window (the X axis' place at y 1066 in an 800 px window, the
# origin's left of it); the datums log their places again whenever the
# camera rests, also after a zoom (mitcad#546). The view's part no card
# covers (ui_free_area, mitcad#5991): an axis' place under the Browser's
# card took the click there.
show_axes() {
  local area vx vy vw vh axis line px py inside count
  # The axis input shows the origin only as its light bulb does (mitcad#1030).
  ui_show_origin
  for _ in $(seq 0 24); do
    area=$(ui_free_area) || ui_fail "$1: the app did not log its view area"
    read -r vx vy vw vh <<< "$area"
    inside=1
    for axis in x y z; do
      line=$(grep "^Datum $axis at " "$UI_LOG" | tail -1)
      if [[ $line =~ \ at\ (-?[0-9]+),(-?[0-9]+)$ ]]; then
        px=${BASH_REMATCH[1]}
        py=${BASH_REMATCH[2]}
        if ((px < vx + 30 || px > vx + vw - 30 || py < vy + 30 || py > vy + vh - 30)); then
          inside=0
        fi
      else
        inside=0
      fi
    done
    if [ "$inside" = 1 ]; then
      echo "ok   $1"
      return
    fi
    count=$(grep -c "^Datum x at " "$UI_LOG")
    xdotool mousemove $(ui_logged_at "Body F2.b0") click 5
    for _ in $(seq 1 20); do
      [ "$(grep -c "^Datum x at " "$UI_LOG")" -gt "$count" ] && break
      sleep 0.2
    done
    ui_sync
  done
  ui_fail "$1: the origin axes' places stayed outside the view"
}

# edit_timeline "Timeline <name>": the cell clicked once and the layout let
# settle before the double-click, as the Windows test's Edit-Timeline. In
# the docked layout the click selects the pattern's bodies, the Browser
# opens its Bodies folder for them and the window grows (the timeline from
# y 749 to 956), so a double-click's second press landed beside the cell
# and selected nothing.
edit_timeline() {
  ui_click_logged "$1"
  ui_wait_idle
  sleep 0.5
  ui_sync
  ui_double_click_logged "$1"
}

# starts_with KEY COMMAND WHAT: COMMAND started by its KEY with the
# selection made before (mitcad#1290): its panel's Pattern Type is Features
# and its Objects row holds the hole's cut. Cancelled, and the selection
# cleared for the next case.
starts_with() {
  ui_mark
  ui_step "$2 ($1)"                        ui_key "$1"
  ui_expect_new "Command $2 started" "$2 started"
  ui_expect_new "Panel $2 choices: object_type=features," "$3: $2's Pattern Type Features"
  ui_expect_new "$2 Objects: 1 feature [feature F4]" "$3: the cut in $2's Objects"
  ui_mark
  ui_step "cancel (Esc)"                   ui_key Escape
  ui_expect_new "Command $2 cancelled" "$2 cancelled"
  ui_step "clear the selection (Esc)"      ui_key Escape
}

ui_start_display
# Keys of the test's own: the four commands have none.
mkdir -p "$UI_CONFIG/Mitcad"
printf '[shortcuts]\nsolid.rectangular_pattern=F7\nsolid.circular_pattern=F8\nsolid.path_pattern=F12\nsolid.mirror=F11\n' \
  >> "$UI_CONFIG/Mitcad/Mitcad.conf"
ui_start_app --open "$WORK/cube.mitcad"
ui_step "fit (F6)"                         ui_key F6
ui_expect_log "Bodies shown: F2.b0" "the cube shown"

echo "--- The Pattern Type from the selection made before (mitcad#1290)"
# The wall's place, for both clicks below (nothing moves the view between
# them). Measure for the log's pick place of the wall: it takes faces, edges
# and vertices, as an idle click does, so its place for the wall is one no
# edge or vertex takes (the patterns' Features input logs places among faces
# only, where the rim may take an idle click; Fillet's, among faces and
# edges, lay on the rim's seam vertex on Windows). Cancelled before the
# clicks.
ui_mark
ui_step "measure (I)"                      ui_key i
ui_expect_new "Pick face F2.b0/$BORE at" "the hole's wall can be picked"
wall=$(ui_pick_at "face F2.b0/$BORE") || ui_failed_within "$wall"
ui_mark
ui_step "cancel (Esc)"                     ui_key Escape
ui_expect_new "Command Measure cancelled" "Measure cancelled"
for command in "F7 Rectangular Pattern" "F8 Circular Pattern"; do
  ui_mark
  ui_step "select the hole's wall"         xdotool mousemove $wall click 1
  ui_expect_new "Selected: 1 face [face $BORE of F2.b0" "the hole's wall selected"
  starts_with "${command%% *}" "${command#* }" "the hole's wall"
done
for command in "F12 Pattern on Path" "F11 Mirror"; do
  ui_mark
  ui_step "select Extrude2 in the timeline" ui_click_logged "Timeline Extrude2"
  ui_expect_new "Selected: 1 feature [feature F4" "the hole's cut selected"
  starts_with "${command%% *}" "${command#* }" "the cut in the timeline"
done

echo "--- A rectangular pattern: symmetric along X, by extent"
ui_mark
ui_step "select Body1 in the browser"      ui_click_logged "Browser Root/Bodies/Body1"
ui_expect_new "Selected: 1 body [body F2.b0]" "Body1 selected"
ui_mark
ui_step "rectangular pattern (F7)"         ui_key F7
ui_expect_new "Panel Rectangular Pattern choices: object_type=bodies, compute=adjust, placement=own, distance_type=spacing, direction_type1=one, layout=grid, direction_type2=one" \
  "a selected body: Bodies; the defaults: spacing, one direction"
ui_expect_new "Rectangular Pattern Objects: 1 body [body F2.b0]" "the selected cube in Objects"
ui_step "the direction input"              ui_click_logged "Panel Rectangular Pattern input direction1"
show_axes "the origin axes in the view"
ui_step "pick the X axis"                  ui_click_logged "Datum x"
ui_expect_new "Rectangular Pattern Direction 1: 1 axis [axis x]" "X picked"
ui_mark
ui_step "Distance Type: Extent"            ui_choose "Panel Rectangular Pattern input distance_type" 1
ui_expect_new "Rectangular Pattern: Distance Type = Extent" "extent chosen"
ui_expect_new "Panel Rectangular Pattern label distance1: Extent" "the length row says Extent"
ui_expect_new "Panel Rectangular Pattern label distance2: Extent 2" "the second one too"
ui_expect_new "Preview Rectangular Pattern: ok" "the preview follows" 30
ui_mark
ui_step "Direction Type: Symmetric"        ui_choose "Panel Rectangular Pattern input direction_type1" 1
ui_expect_new "Rectangular Pattern: Direction Type = Symmetric" "symmetric chosen"
ui_expect_new "Preview Rectangular Pattern: ok" "the preview follows" 30
expect_hidden "Panel Rectangular Pattern input flip1" "Flip hidden while symmetric"
ui_mark
ui_step "extent 40"                        ui_type_in "Panel Rectangular Pattern input distance1" "40"
ui_expect_new "Rectangular Pattern Extent: 40 = 40 mm" "40 mm from the first to the last"
ui_step "the second direction input"       ui_click_logged "Panel Rectangular Pattern input direction2"
show_axes "the origin axes in the view"
ui_step "pick the Y axis"                  ui_click_logged "Datum y"
ui_expect_new "Rectangular Pattern Direction 2: 1 axis [axis y]" "Y picked"
ui_step "quantity 3"                       ui_type_in "Panel Rectangular Pattern input quantity2" "3"
ui_mark
ui_step "extent 100"                       ui_type_in "Panel Rectangular Pattern input distance2" "100"
ui_expect_new "Rectangular Pattern Extent 2: 100 = 100 mm" "100 mm from the first to the last"
ui_expect_new "Preview Rectangular Pattern: ok" "previewed" 30
ui_mark
ui_step "OK (Enter)"                       ui_key Return
ui_expect_new "Added rectangular pattern of 1 bodies: direction 1 symmetric, quantity 3, extent 40 mm; direction 2 one direction, quantity 3, extent 100 mm" \
  "the definition logged" 30
ui_expect_new "Added Rectangular Pattern as F5" "RectangularPattern1 added" 30

echo "--- A circular pattern: symmetric about Z in 90 degrees"
ui_mark
ui_step "circular pattern (F8)"            ui_key F8
ui_expect_new "Panel Circular Pattern checks: symmetric=off" "not symmetric by default"
ui_step "pick Body1"                       ui_click_logged "Body F2.b0"
ui_step "the axis input"                   ui_click_logged "Panel Circular Pattern input axis"
show_axes "the origin axes in the view"
ui_step "pick the Z axis"                  ui_click_logged "Datum z"
ui_expect_new "Circular Pattern Axis: 1 axis [axis z]" "Z picked"
ui_step "quantity 3"                       ui_type_in "Panel Circular Pattern input quantity" "3"
ui_step "angle 90"                         ui_type_in "Panel Circular Pattern input angle" "90"
ui_mark
ui_step "Symmetric"                        ui_click_logged "Panel Circular Pattern input symmetric"
ui_expect_new "Circular Pattern: Symmetric = on" "symmetric checked"
ui_expect_new "Preview Circular Pattern: ok" "the preview follows" 30
[ -n "$SHOT" ] && ui_capture "$SHOT"
ui_mark
ui_step "OK (Enter)"                       ui_key Return
ui_expect_new "Added circular pattern of 1 bodies: symmetric, quantity 3, angle 90 deg" "the definition logged" 30
ui_expect_new "Added Circular Pattern as F6" "CircularPattern1 added" 30

echo "--- The stored definitions and the copies' places"
ui_mark
ui_step "save (Ctrl+S)"                    ui_key ctrl+s
ui_expect_new "Saved " "saved" 30
# Element e of the rectangular pattern is body F5.b(e-1), e = k1 + 3 k2:
# along X at 0, +20, -20 (symmetric), along Y at 0, +50, +100. The circular
# pattern's elements at +45 and -45 degrees. The centre is the centre of
# mass: the hole in the top puts it below 5 mm,
# (1000 * 5 - 36 pi * 8) / (1000 - 36 pi).
cat > "$WORK/check.json" << 'EOF'
[
  {"expect": {"bodies": 11}},
  {"expect": {"query": {"query": "feature", "uid": "F5"}, "result": {
    "type": "rectangular_pattern", "def": {"direction1": {"symmetric": true}, "distance_type": "extent"}}}},
  {"expect": {"query": {"query": "feature", "uid": "F6"}, "result": {
    "type": "circular_pattern", "def": {"symmetric": true}}}},
  {"expect": {"body": "F5.b0", "center": [45, 25, 4.617441665044314]}},
  {"expect": {"body": "F5.b1", "center": [5, 25, 4.617441665044314]}},
  {"expect": {"body": "F5.b2", "center": [25, 75, 4.617441665044314]}},
  {"expect": {"body": "F5.b7", "center": [5, 125, 4.617441665044314]}},
  {"expect": {"body": "F6.b0", "center": [0, 35.35533905932738, 4.617441665044314]}},
  {"expect": {"body": "F6.b1", "center": [35.35533905932738, 0, 4.617441665044314]}}
]
EOF
"$CLI" run "$WORK/check.json" --open "$WORK/cube.mitcad" > "$WORK/check.log" 2>&1 ||
  { cat "$WORK/check.log"; ui_fail "the saved design"; }
echo "ok   stored: direction 1 symmetric, extent; the circular pattern symmetric; the copies on both sides"

echo "--- Opened again: the panels show the stored options"
# The first start's log goes with the next one.
grep -q "Recompute failed" "$UI_LOG" && ui_fail "a recompute failed"
ui_stop_app
ui_start_app --open "$WORK/cube.mitcad"
ui_mark
ui_step "edit RectangularPattern1"         edit_timeline "Timeline RectangularPattern1"
ui_expect_new "Editing F5 with Rectangular Pattern" "editing the pattern"
ui_expect_new "Panel Rectangular Pattern choices: object_type=bodies, compute=adjust, placement=own, distance_type=extent, direction_type1=symmetric, layout=grid, direction_type2=one" \
  "Extent and Symmetric shown"
ui_expect_new "Panel Rectangular Pattern label distance1: Extent" "the length row says Extent"
ui_mark
ui_step "cancel (Esc)"                     ui_key Escape
ui_expect_new "Command Rectangular Pattern cancelled" "left as it was"
ui_mark
ui_step "edit CircularPattern1"            edit_timeline "Timeline CircularPattern1"
ui_expect_new "Editing F6 with Circular Pattern" "editing the circular pattern"
ui_expect_new "Panel Circular Pattern checks: symmetric=on" "Symmetric checked"
ui_mark
ui_step "cancel (Esc)"                     ui_key Escape
ui_expect_new "Command Circular Pattern cancelled" "left as it was"
grep -q "Recompute failed" "$UI_LOG" && ui_fail "a recompute failed"
ui_finish "UI pattern options test"
