#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/browser app/framework/HybridAssembly.cpp app/view/FirstBodiesFit.hpp app/MainWindowBrowserHover.cpp
# check-all sources: core/model/src/document/components.rs core/model-api/src/components.rs
# The browser (U3) through the real UI, on a part with a component placed
# 40 mm along X:
#   - The rows' layout (mitcad#10): a compact width; each light bulb just
#     before its row's icon and name, indented with the row; a component's
#     radio button right after its name.
#   - Light bulbs hide and show a body, a sketch, a plane and an occurrence;
#     the project file keeps them, undo takes them back.
#   - Five light bulbs clicked quickly, faster than the double-click interval,
#     the mouse moving a little during each press (mitcad#344): each row
#     toggles once and the selection does not change; every body hidden and
#     shown again leaves the view where it was (no fit of one body alone).
#   - Rename in place (double-click, the context menu; a component's only,
#     default-named body is renamed with it, mitcad#291), activate a
#     component with its radio button.
#   - Selecting a row selects in the view; a face of the placed body is
#     picked in the view with its occurrence, and Find in Browser selects
#     its body's row.
#   - The pointer over a body's and a component's row highlights their
#     bodies in the view, off the rows the highlight goes; nothing is
#     meshed, the selection and the view stay (mitcad#1022; the large
#     assembly's timing: tools/ui-browser-hover-test.sh).
#   - The context menu: Isolate, Copy and Paste (a new occurrence, placed
#     with Move/Copy: OK keeps it there, Cancel takes it back), Paste
#     New (a new component), Ground, Delete, New Component, Create Sketch on
#     an origin plane, Look At; the document's units.
#   - The eye swipe (mitcad#5167, GitHub mitcad/Mitcad#1700), on four pins
#     in the root's Bodies folder and a placed component: a press on pin 1's
#     eye dragged to pin 4's hides the four, one press logged, the selection
#     unchanged, one undo step (Hide Bodies); rows of mixed states all end
#     hidden; Esc during a swipe (up) takes every row back, and Redo then
#     changes no row (mitcad#5186); rows dimmed by
#     Isolate and rows hidden with the component above them are left as
#     they are.
#   - A long list (mitcad#318): a pick in the view scrolls the tree to its
#     row out of sight; Ctrl+click on a row below, the first selected row
#     scrolled away, keeps the scroll position and both rows selected. An
#     eye swipe held below the rows scrolls them and hides the rows coming
#     under the pointer, one undo step (mitcad#5167).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-browser-test.sh [screenshot.png]
# check-all sources: tools/cli

source "$(dirname "$0")/ui-test-lib.sh"

SHOT=${1:-}
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
WORK=$(mktemp -d /tmp/mitcad-ui-browser.XXXXXX)
FILE=$WORK/assembly.mitcad
trap 'ui_cleanup; rm -rf "$WORK"' EXIT

# expect_file expression expected description: a Python expression on the
# saved project file (doc).
expect_file() {
  local actual
  actual=$(python3 -c 'import json, sys; doc = json.load(open(sys.argv[1])); print(eval(sys.argv[2]))' \
    "$FILE" "$1") || ui_fail "$3: cannot read $FILE"
  [ "$actual" = "$2" ] || ui_fail "$3: $1 is '$actual', expected '$2'"
  echo "ok   $3"
}

save() {
  ui_mark
  ui_key ctrl+s
  ui_expect_new "Saved $FILE" "saved"
}

# Sketch1 (F1) 30 x 20, Extrude1 (F2) 10 up: Body1; Extrude2 (F3) 4 down as
# a new component, Component1:1 (O1) moved 40 mm along X: Body2; Plane1 (F4);
# Plane2 (F5) in Component1, below Body2.
cat > "$WORK/model.json" << 'EOF'
[
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 30, "height": 20},
  {"cmd": "add_feature", "def": {"type": "extrude",
    "profiles": [{"sketch": "F1", "region": "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}"}],
    "extent": {"type": "distance", "distance": 10}, "operation": "new_body"}},
  {"cmd": "add_feature", "def": {"type": "extrude",
    "profiles": [{"sketch": "F1", "region": "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}"}],
    "extent": {"type": "distance", "distance": -4}, "operation": "new_component"}},
  {"cmd": "set_occurrence_transform", "occurrence": "Component1:1", "transform": {"translation": [40, 0, 0]}},
  {"cmd": "add_feature", "def": {"type": "construction_plane",
    "definition": {"type": "offset", "plane": "xy", "distance": 15}}},
  {"cmd": "add_feature", "component": "Component1", "def": {"type": "construction_plane",
    "definition": {"type": "offset", "plane": "xy", "distance": -10}}}
]
EOF
"$CLI" run "$WORK/model.json" --save "$FILE" > "$WORK/cli.log" 2>&1 || { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; }

ui_start_display
ui_start_app --open "$FILE"
ui_step "fit (F6)"                       ui_key F6
ui_expect_log "Browser Root/Bodies/Body1 at" "the browser lists Body1"
ui_expect_log "Browser Root/Component1:1/Bodies/Body2 at" "and Body2 in Component1:1"
ui_expect_log "Bodies shown: F2.b0, F3.b0 in O1" "both bodies shown"
ui_expect_log "Browser sketch DOF: Sketch1 0" "Sketch1 is fully constrained: a lock on its icon (P9)"

echo "--- The rows' layout (mitcad#10)"
width=$(grep -o "^Browser width [0-9]*.*" "$UI_LOG" | tail -1)
[[ $width =~ ^Browser\ width\ ([0-9]+)$ ]] || ui_fail "no browser width logged, or it scrolls sideways: '$width'"
width=${BASH_REMATCH[1]}
[ "$width" -ge 200 ] && [ "$width" -le 260 ] || ui_fail "the browser opens $width px wide"
echo "ok   the browser opens $width px wide, without a horizontal scroll bar"
# Each light bulb is on its row, just before the icon and the name, and
# moves in with the row's depth.
last_eye=0
for path in Root/Bodies Root/Bodies/Body1 Root/Component1:1 Root/Component1:1/Bodies \
  Root/Component1:1/Bodies/Body2; do
  read -r ex ey <<< "$(ui_logged_at "Browser eye $path")"
  read -r nx ny <<< "$(ui_logged_at "Browser $path")"
  [ "$ey" = "$ny" ] && [ "$ex" -lt "$nx" ] && [ $((nx - ex)) -lt 90 ] ||
    ui_fail "the light bulb of $path ($ex,$ey) is not next to its name ($nx,$ny)"
  case $path in
    */Body1 | */Body2 | */Component1:1/Bodies)
      [ "$ex" -gt "$last_eye" ] || ui_fail "the light bulb of $path is not indented" ;;
  esac
  last_eye=$ex
done
echo "ok   the light bulbs are before their rows' names, indented with them"
# The radio buttons follow their names, well inside the panel.
for path in Root Root/Component1:1; do
  read -r rx ry <<< "$(ui_logged_at "Browser radio $path")"
  read -r nx ny <<< "$(ui_logged_at "Browser $path")"
  [ "$ry" = "$ny" ] && [ "$rx" -gt "$nx" ] && [ $((rx - nx)) -lt 80 ] && [ "$rx" -lt $((width - 20)) ] ||
    ui_fail "the radio button of $path ($rx,$ry) does not follow its name ($nx,$ny)"
done
echo "ok   the radio buttons follow the components' names"

echo "--- Light bulbs"
ui_mark
ui_step "hide Body1"                     ui_click_logged "Browser eye Root/Bodies/Body1"
ui_expect_new "Visibility Root/Bodies/Body1: hidden" "Body1 hidden"
ui_expect_new "Bodies shown: F3.b0 in O1" "only Body2 is shown"
ui_step "show Sketch1 (used, so hidden)" ui_click_logged "Browser eye Root/Sketches/Sketch1"
ui_expect_new "Visibility Root/Sketches/Sketch1: shown" "Sketch1 shown"
ui_step "hide Plane1"                    ui_click_logged "Browser eye Root/Construction/Plane1"
ui_expect_new "Visibility Root/Construction/Plane1: hidden" "Plane1 hidden"
ui_step "hide Component1:1"              ui_click_logged "Browser eye Root/Component1:1"
ui_expect_new "Bodies shown: none" "nothing shown"
save
expect_file '[b.get("visible") for b in doc["bodies"]]' "[False, None]" "Body1 hidden in the file"
expect_file '[f.get("visible") for f in doc["features"]]' "[True, None, None, False, None]" \
  "Sketch1 shown and Plane1 hidden in the file"
expect_file 'doc["occurrences"][0].get("visible")' "False" "Component1:1 hidden in the file"
for step in "Hide Component1:1" "Hide Plane1" "Show Sketch1" "Hide Body1"; do
  ui_mark
  ui_step "undo"                         ui_key ctrl+z
  ui_expect_new "Undo: $step" "undo: $step"
done
ui_expect_new "Bodies shown: F2.b0, F3.b0 in O1" "both bodies shown again"

echo "--- Quick clicks on light bulbs (mitcad#344)"
# Five light bulbs clicked one after the other, faster than the double-click
# interval, the mouse moving a little while each button is down. Each click
# toggles its row once and the selection stays what it was: the view's pressed
# row (the Body1 row clicked first) must not start a range selection.
ui_step "select the Body1 row"           ui_click_logged "Browser Root/Bodies/Body1"
ui_expect_new "Browser selected: Root/Bodies/Body1" "the Body1 row selected"
quick_paths="Root/Bodies/Body1 Root/Sketches/Sketch1 Root/Construction/Plane1 Root/Component1:1 Root/Component1:1/Construction/Plane2"
quick_eyes() {
  local path ex ey cmd=()
  for path in $quick_paths; do
    read -r ex ey <<< "$(ui_logged_at "Browser eye $path")"
    cmd+=(mousemove "$ex" "$ey" mousedown 1 mousemove_relative -- 2 1 mouseup 1)
  done
  xdotool "${cmd[@]}"
}
selected_before=$(grep "^Browser selected: " "$UI_LOG" | tail -1)
# Where the bodies are in the view now: every body hidden and shown again
# leaves the view as it is (the fit of a design's first bodies, mitcad#467,
# is once per design; it fitted Body1 alone and left the placed body out of
# the window).
body_places() { printf '%s | %s' "$(grep "^Body F2.b0 at " "$UI_LOG" | tail -1)" \
  "$(grep "^Body F3.b0 in O1 at " "$UI_LOG" | tail -1)"; }
places_before=$(body_places)
ui_mark
ui_step "click five light bulbs quickly"  quick_eyes
ui_wait_idle
for path in $quick_paths; do
  ui_expect_new "Visibility $path: " "$path toggled"
done
toggles=$(tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -c "^Visibility ")
[ "$toggles" = 5 ] || ui_fail "five quick clicks gave $toggles visibility changes"
clicks=$(tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -c "^Eye click .* (press)$")
[ "$clicks" = 5 ] || ui_fail "five quick clicks were logged as $clicks eye clicks"
echo "ok   each light bulb toggled once ($toggles changes, $clicks eye clicks)"
selected_after=$(grep "^Browser selected: " "$UI_LOG" | tail -1)
[ "$selected_after" = "$selected_before" ] || ui_fail "the selection changed: '$selected_before' -> '$selected_after'"
echo "ok   the selection is unchanged ($selected_after)"
ui_mark
ui_step "click them again quickly"        quick_eyes
ui_wait_idle
toggles=$(tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -c "^Visibility .*: shown")
[ "$toggles" -ge 4 ] || ui_fail "the second round showed only $toggles of 5"
selected_after=$(grep "^Browser selected: " "$UI_LOG" | tail -1)
[ "$selected_after" = "$selected_before" ] || ui_fail "the selection changed in the second round"
echo "ok   a second round toggles them back, the selection still unchanged"
ui_expect_log "Bodies shown: F2.b0, F3.b0 in O1" "both bodies shown again"
ui_sync
places_after=$(body_places)
[ "$places_after" = "$places_before" ] ||
  ui_fail "the view moved when the bodies were shown again: '$places_before' -> '$places_after'"
echo "ok   the bodies are where they were in the view ($places_after)"

echo "--- Rename and activate"
ui_mark
ui_step "double-click Body1"             ui_double_click_logged "Browser Root/Bodies/Body1"
ui_expect_new "Renaming Root/Bodies/Body1" "Body1 renamed in place"
ui_step "type Plate, Enter"              xdotool type --delay 40 "Plate"
ui_key Return
ui_expect_new "Renamed Body1 to Plate" "Body1 is Plate"
ui_expect_new "Browser Root/Bodies/Plate at" "the row shows the new name"
ui_mark
ui_step "right-click Component1:1"       ui_click_logged "Browser Root/Component1:1" 3
ui_step "choose Rename"                  ui_menu_choose "Rename"
ui_expect_new "Renaming Root/Component1:1" "the component renamed in place"
ui_step "type Bracket, Enter"            xdotool type --delay 40 "Bracket"
ui_key Return
ui_expect_new "Renamed Component1:1 to Bracket" "Component1 is Bracket"
ui_expect_new "Browser radio Root/Bracket:1 at" "its occurrence is Bracket:1"
# Its only body, Body2, had a default name: renamed with it (mitcad#291).
ui_expect_new "Renamed body F3.b0 with its component to Bracket" "Body2 renamed with its component"
ui_expect_new "Browser Root/Bracket:1/Bodies/Bracket at" "the browser shows the body's new name"
ui_mark
ui_step "activate Bracket (radio)"       ui_click_logged "Browser radio Root/Bracket:1"
ui_expect_new "Activated Bracket" "Bracket active"
save
expect_file 'doc.get("active_component"), [b["name"] for b in doc["bodies"]]' "('C1', ['Plate', 'Bracket'])" \
  "the active component and the new names in the file"
ui_mark
ui_step "activate Root (radio)"          ui_click_logged "Browser radio Root"
ui_expect_new "Activated Root" "the root active again"

echo "--- Selection both ways"
ui_mark
ui_step "click the Plate row"            ui_click_logged "Browser Root/Bodies/Plate"
ui_expect_new "Selected: 1 body [body F2.b0]" "the row selected the body in the view"
ui_mark
ui_step "click Body2 in the view"        ui_click_logged "Body F3.b0 in O1"
ui_expect_new "Selected: 1 face [face F3:" "a face of the placed body picked"
ui_expect_new " of F3.b0 in O1]" "with its occurrence"
ui_expect_new "Browser selected: nothing" "a face has no row"
ui_mark
ui_step "right-click Body2 in the view"  ui_click_logged "Body F3.b0 in O1" 3
ui_step "choose Find in Browser"         ui_menu_choose "Find in Browser"
ui_expect_new "Browser selected: Root/Bracket:1/Bodies/Bracket" "Find in Browser selected its row"
ui_mark
ui_step "click the component's plane"    ui_click_logged "Browser Root/Bracket:1/Construction/Plane2"
ui_expect_new "Selected: 1 plane [plane F5 in O1]" "a datum of the placed component, with its occurrence"

echo "--- The pointer over a row highlights its bodies in the view (mitcad#1022)"
# A body's row highlights the body, a component's row the bodies of its
# occurrence; nothing is meshed, and the selection, the visibility and the
# camera stay as they are. Off the rows, the highlight goes.
ui_sync
selected_before=$(grep "^Browser selected: " "$UI_LOG" | tail -1)
places_before=$(body_places)
ui_mark
ui_step "point at the Plate row"         xdotool mousemove $(ui_logged_at "Browser Root/Bodies/Plate")
ui_expect_new "Browser hover highlight: Root/Bodies/Plate (1 bodies), " "the body's row highlights it"
ui_step "point at the Bracket:1 row"     xdotool mousemove $(ui_logged_at "Browser Root/Bracket:1")
ui_expect_new "Browser hover highlight: Root/Bracket:1 (1 bodies), " "the component's row highlights its body"
ui_step "point at the view"              xdotool mousemove $(ui_view_at 3 50)
ui_expect_new "Browser hover highlight: none (0 bodies), " "the highlight goes with the pointer"
ui_sync
hovers=$(tail -n +$((UI_MARK + 1)) "$UI_LOG")
grep -E "^Browser hover highlight: .*, [1-9][0-9]* faces meshed$" <<< "$hovers" &&
  ui_fail "a hover meshed faces"
grep -qE "^(Selected: |Browser selected: |View body highlights: |Visibility )" <<< "$hovers" &&
  ui_fail "the hover changed the selection or the visibility"
[ "$(grep "^Browser selected: " "$UI_LOG" | tail -1)" = "$selected_before" ] ||
  ui_fail "the selection changed with the hover"
[ "$(body_places)" = "$places_before" ] || ui_fail "the view moved with the hover"
echo "ok   nothing meshed; the selection ($selected_before), the visibility and the view unchanged"

echo "--- Isolate"
ui_mark
ui_step "right-click the body's row"        ui_click_logged "Browser Root/Bracket:1/Bodies/Bracket" 3
ui_step "choose Isolate"                 ui_menu_choose "Isolate"
ui_expect_new "Bodies shown: F3.b0 in O1" "only Bracket's body shown"
# Saved in the document (P9), and back when it opens.
save
expect_file 'doc["display"]' "{'isolated': [{'body': 'F3.b0', 'occurrence': 'O1'}]}" "the isolation saved"
ui_stop_app
ui_start_app --open "$FILE"
ui_expect_log "Bodies shown: F3.b0 in O1" "still isolated after opening the file"
ui_mark
ui_step "right-click the body's row"        ui_click_logged "Browser Root/Bracket:1/Bodies/Bracket" 3
ui_step "choose Unisolate"               ui_menu_choose "Unisolate"
ui_expect_new "Bodies shown: F2.b0, F3.b0 in O1" "all shown again"

echo "--- Copy, Paste, Paste New, Ground, Delete, New Component"
ui_mark
ui_step "right-click Bracket:1"          ui_click_logged "Browser Root/Bracket:1" 3
ui_step "choose Copy"                    ui_menu_choose "Copy"
ui_expect_new "Copied Bracket:1" "copied"
ui_step "right-click Root"               ui_click_logged "Browser Root" 3
ui_step "choose Paste"                   ui_menu_choose "Paste"
ui_expect_new "Pasted Bracket:1 as Bracket:2" "a second occurrence"
# Move/Copy opens on the copy (P9).
ui_expect_new "Command Move/Copy started" "Move/Copy opens on it"
ui_expect_new "Panel Move/Copy choices: move_type=components" "moving the component"
ui_expect_new "Panel Move/Copy input tx at" "the panel is laid out"
ui_step "50 mm along X"                  ui_type_in "Panel Move/Copy input tx" "50"
ui_expect_new "Preview Move/Copy: ok" "previewed"
ui_step "OK (Enter)"                     ui_key Return
ui_expect_new "Placed Bracket:2 at (90, 0, 0)" "placed where it was moved, 50 mm from Bracket:1"
ui_expect_new "Bodies shown: F2.b0, F3.b0 in O1, F3.b0 in O2" "Body2 shown twice"
tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -q "Timeline Move" && ui_fail "the paste left a Move in the timeline"
echo "ok   no Move in the timeline: the copy's own placement"
ui_mark
ui_step "undo (Ctrl+Z)"                  ui_key ctrl+z
ui_expect_new "Undo: Paste Bracket:2" "paste and placement are one undo step"
ui_step "redo (Ctrl+Y)"                  ui_key ctrl+y
ui_expect_new "Bodies shown: F2.b0, F3.b0 in O1, F3.b0 in O2" "pasted again"
ui_mark
ui_step "right-click Root"               ui_click_logged "Browser Root" 3
ui_step "choose Paste"                   ui_menu_choose "Paste"
ui_expect_new "Command Move/Copy started" "Move/Copy opens again"
ui_step "cancel (Esc)"                   ui_key Escape
ui_expect_new "Paste of Bracket:3 cancelled" "Cancel takes the paste back"
ui_expect_new "Bodies shown: F2.b0, F3.b0 in O1, F3.b0 in O2" "two occurrences again"
ui_mark
ui_step "right-click Root"               ui_click_logged "Browser Root" 3
ui_step "choose Paste New"               ui_menu_choose "Paste New"
ui_expect_new "Pasted Bracket:1 (new component) as" "a new component with its own definition"
ui_expect_new "Command Move/Copy started" "Move/Copy opens on it too"
ui_step "keep it there (Enter)"          ui_key Return
ui_expect_new "Placed " "placed"
ui_mark
ui_step "right-click Bracket:2"          ui_click_logged "Browser Root/Bracket:2" 3
ui_step "choose Ground"                  ui_menu_choose "Ground"
ui_expect_new "Ground Bracket:2" "grounded"
save
expect_file '[o.get("grounded", False) for o in doc["occurrences"]]' "[False, True, False]" \
  "Bracket:2 grounded in the file"
ui_mark
ui_step "right-click Bracket:2"          ui_click_logged "Browser Root/Bracket:2" 3
ui_step "choose Delete"                  ui_menu_choose "Delete"
ui_expect_new "Deleted Bracket:2" "the occurrence deleted"
ui_mark
ui_step "right-click Root"               ui_click_logged "Browser Root" 3
ui_step "choose New Component"           ui_menu_choose "New Component"
# The root has a modelled body: asked first (mitcad#171, ui-hybrid-test.sh).
ui_expect_new "Hybrid assembly question: Root has" "asked about a hybrid assembly"
ui_focus_dialog '^Hybrid Assembly$'
ui_step "continue as is (Alt+O)"         ui_key alt+o
ui_focus_main
ui_expect_new "New component in Root" "a new component"
# The new row is the last: below the rows in sight when the tree is taller
# than the panel, so scroll down until the app logs it.
for _ in 1 2 3 4 5 6 7 8; do
  tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -qE "Browser radio Root/Component[0-9]+:1 at" && break
  ui_browser_wheel down
done
tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -qE "Browser radio Root/Component[0-9]+:1 at" ||
  ui_fail "the new component has no row"
echo "ok   its row is there"

echo "--- The origin: Create Sketch, Look At"
ui_mark
ui_step "show the origin"                ui_click_logged "Browser eye Root/Origin"
ui_expect_new "Visibility Root/Origin: shown" "origin shown"
ui_expect_new "Datum xy at" "the origin planes are in the view"
save
expect_file 'doc["display"]["origin"]' "True" "the Origin's light bulb saved (P9)"
ui_step "select the Origin row"          ui_click_logged "Browser Root/Origin"
ui_step "expand it (Right)"              ui_key Right
ui_expect_new "Browser Root/Origin/XY at" "the origin's rows"
ui_mark
ui_step "right-click XY"                 ui_click_logged "Browser Root/Origin/XY" 3
ui_step "choose Create Sketch"           ui_menu_choose "Create Sketch"
ui_expect_new "Sketch started on xy" "a sketch on XY from the browser"
ui_step "finish the empty sketch"        ui_key ctrl+Return
ui_expect_new "Sketch finished" "sketch left"
ui_mark
ui_step "right-click Plane1"             ui_click_logged "Browser Root/Construction/Plane1" 3
ui_step "choose Look At"                 ui_menu_choose "Look At"
ui_expect_new "Look at plane F4" "looking at Plane1"
[ -n "$SHOT" ] && ui_capture "$SHOT"

echo "--- Units"
ui_step "select Design Settings"       ui_click_logged "Browser Root/Design Settings"
ui_step "expand it (Right)"              ui_key Right
ui_expect_log "Browser Root/Design Settings/Units: mm at" "the unit row"
ui_step "double-click the unit"          ui_double_click_logged "Browser Root/Design Settings/Units: mm"
ui_focus_dialog '^Units$'
ui_mark
ui_step "choose in (Down x3, Enter)"     ui_key Down Down Down Return
ui_focus_main
ui_expect_new "Units: in" "the document's unit is the inch"
ui_expect_new "Browser Root/Design Settings/Units: in at" "the row shows it"
grep -q "Recompute failed" "$UI_LOG" && ui_fail "a recompute failed"


echo "--- Eye swipe (mitcad#5167, GitHub mitcad/Mitcad#1700)"
ui_stop_app
# Four pins in the root's Bodies folder, as the report has them: Sketch1
# (F1), Extrude1..Extrude4 (F2..F5) as Body1 pin 1..Body1 pin 4 (F2.b0 ..
# F5.b0); Extrude5 (F6) 4 down as a new component, Component1:1 (O1, F6.b0)
# 40 mm along X.
{
  echo '['
  echo '  {"cmd": "sketch.create"},'
  echo '  {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 30, "height": 20},'
  for i in 1 2 3 4; do
    echo '  {"cmd": "add_feature", "def": {"type": "extrude",'
    echo '    "profiles": [{"sketch": "F1", "region": "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}"}],'
    echo "    \"extent\": {\"type\": \"distance\", \"distance\": $((i * 5))}, \"operation\": \"new_body\"}},"
  done
  echo '  {"cmd": "add_feature", "def": {"type": "extrude",'
  echo '    "profiles": [{"sketch": "F1", "region": "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}"}],'
  echo '    "extent": {"type": "distance", "distance": -4}, "operation": "new_component"}},'
  echo '  {"cmd": "set_occurrence_transform", "occurrence": "Component1:1", "transform": {"translation": [40, 0, 0]}},'
  for i in 1 2 3; do
    echo "  {\"cmd\": \"rename_body\", \"uid\": \"F$((i + 1)).b0\", \"name\": \"Body1 pin $i\"},"
  done
  echo '  {"cmd": "rename_body", "uid": "F5.b0", "name": "Body1 pin 4"}'
  echo ']'
} > "$WORK/pins.json"
"$CLI" run "$WORK/pins.json" --save "$WORK/pins.mitcad" > "$WORK/cli-pins.log" 2>&1 ||
  { cat "$WORK/cli-pins.log"; ui_fail "mitcad-cli (pins)"; }
ui_start_app --open "$WORK/pins.mitcad"
ui_step "fit (F6)"                       ui_key F6
PINS="Bodies shown: F2.b0, F3.b0, F4.b0, F5.b0, F6.b0 in O1"
ui_expect_log "$PINS" "the four pins and the component's body shown"
ui_expect_log "Browser eye Root/Bodies/Body1 pin 4 at" "the pins' eyes are in sight"
# swipe_eyes from to: a press on the eye of the row `from`, moved over the
# rows to the eye of `to` (up or down), let go there.
swipe_eyes() { ui_drag_logged "Browser eye $1" "Browser eye $2"; }
# expect_line "line" description: that whole line logged since the mark
# (ui_expect_new finds a part of a line: "Bodies shown: F3.b0" would be
# found in a longer list).
expect_line() {
  local _
  for _ in $(seq 1 50); do
    grep -qxF -- "$1" < <(tail -n +$((UI_MARK + 1)) "$UI_LOG") && { echo "ok   $2"; return; }
    sleep 0.2
  done
  ui_fail "$2: '$1' not logged since the mark"
}
P="Root/Bodies/Body1 pin"

# The report's case: a press on pin 1's eye dragged to pin 4's hides the
# four, one undo step; nothing is selected.
ui_mark
ui_step "select the component's row"     ui_click_logged "Browser Root/Component1:1"
ui_expect_new "Browser selected: Root/Component1:1" "the component's row selected"
selected_before=$(grep "^Browser selected: " "$UI_LOG" | tail -1)
ui_mark
ui_step "swipe pin 1's eye to pin 4's"   swipe_eyes "$P 1" "$P 4"
ui_expect_new "Eye swipe $P 1: hidden 3 (Body1 pin 2, Body1 pin 3, Body1 pin 4)" "one swipe hid the four pins"
ui_expect_new "Bodies shown: F6.b0 in O1" "only the component's body is shown"
clicks=$(tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -c "^Eye click .* (press)$")
[ "$clicks" = 1 ] || ui_fail "the swipe was logged as $clicks eye clicks"
selected_after=$(grep "^Browser selected: " "$UI_LOG" | tail -1)
[ "$selected_after" = "$selected_before" ] || ui_fail "the swipe changed the selection: '$selected_after'"
echo "ok   one eye press, the selection unchanged ($selected_after)"
ui_mark
ui_step "undo (Ctrl+Z)"                  ui_key ctrl+z
ui_expect_new "Undo: Hide Bodies" "the swipe is one undo step"
ui_expect_new "$PINS" "the four pins shown again"

# Mixed states: pin 3 hidden first; the swipe hides the others, pin 3 is
# already as the first row's new state.
ui_mark
ui_step "hide pin 3"                     ui_click_logged "Browser eye $P 3"
ui_expect_new "Visibility $P 3: hidden" "pin 3 hidden"
ui_mark
ui_step "swipe pin 1's eye to pin 4's"   swipe_eyes "$P 1" "$P 4"
ui_expect_new "Eye swipe row $P 3: already so" "pin 3 left hidden"
ui_expect_new "Eye swipe $P 1: hidden 2 (Body1 pin 2, Body1 pin 4)" "the rows of mixed states all end hidden"
ui_expect_new "Bodies shown: F6.b0 in O1" "every pin hidden"
ui_mark
ui_step "undo (Ctrl+Z)"                  ui_key ctrl+z
ui_expect_new "Undo: Hide Bodies" "the swipe's one step"
ui_expect_new "Bodies shown: F2.b0, F3.b0, F5.b0, F6.b0 in O1" "pin 3 still hidden by its own click"
ui_mark
ui_step "undo (Ctrl+Z)"                  ui_key ctrl+z
ui_expect_new "Undo: Hide Body1 pin 3" "pin 3's own click"
ui_expect_new "$PINS" "every pin shown"

# Esc during a swipe (up from pin 4 to pin 1): every row as before it.
read -r fx fy <<< "$(ui_logged_at "Browser eye $P 4")"
read -r tx ty <<< "$(ui_logged_at "Browser eye $P 1")"
ui_mark
ui_apart "$fx" "$fy"
xdotool mousemove "$fx" "$fy" mousedown 1
for i in 1 2 3 4 5 6 7 8; do
  xdotool mousemove $((fx + (tx - fx) * i / 8)) $((fy + (ty - fy) * i / 8))
  sleep 0.08
done
ui_expect_new "Eye swipe row $P 1: hidden" "the swipe up reached pin 1"
ui_expect_new "Bodies shown: F6.b0 in O1" "the view shows the pins hidden while the button is down"
ui_step "Esc, the button still down"     ui_key Escape
ui_expect_new "Eye swipe $P 4: taken back 4" "Esc took the swipe back"
xdotool mouseup 1
ui_expect_new "$PINS" "every pin shown again"
ui_sync
tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -q "^Eye swipe $P 4: hidden" && ui_fail "the cancelled swipe still ended"
echo "ok   the release after Esc changes nothing"
# Redo right after the Esc (mitcad#5186): the swipe's steps were dropped,
# not kept for Redo, so no row changes (before, Redo hid pin 4 again).
ui_mark
ui_step "redo (Ctrl+Y)"                  ui_key ctrl+y
ui_sync
tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -q "^Redo: ." && ui_fail "Redo after Esc redid a step of the cancelled swipe"
tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep "^Bodies shown: " | grep -qvxF -- "$PINS" &&
  ui_fail "Redo after Esc changed a row's visibility"
echo "ok   Redo after Esc changes no row"

# Rows dimmed by Isolate are left as they are.
ui_mark
ui_step "right-click pin 2's row"        ui_click_logged "Browser $P 2" 3
ui_step "choose Isolate"                 ui_menu_choose "Isolate"
expect_line "Bodies shown: F3.b0" "pin 2 isolated"
ui_mark
ui_step "swipe pin 2's eye to pin 4's"   swipe_eyes "$P 2" "$P 4"
ui_expect_new "Eye swipe $P 2: hidden 0; left 2 (Body1 pin 3, Body1 pin 4)" "the rows dimmed by Isolate left"
ui_expect_new "Bodies shown: none" "pin 2 hidden by its press"
ui_mark
ui_step "undo (Ctrl+Z)"                  ui_key ctrl+z
ui_expect_new "Undo: Hide Body1 pin 2" "the first row's own step, named as its click's"
expect_line "Bodies shown: F3.b0" "pin 2 shown again, still isolated"
ui_mark
ui_step "right-click pin 2's row"        ui_click_logged "Browser $P 2" 3
ui_step "choose Unisolate"               ui_menu_choose "Unisolate"
ui_expect_new "$PINS" "all shown again"

# Rows hidden with an occurrence above them are left as they are.
ui_mark
ui_step "hide Component1:1"              ui_click_logged "Browser eye Root/Component1:1"
expect_line "Bodies shown: F2.b0, F3.b0, F4.b0, F5.b0" "the component hidden"
ui_mark
ui_step "swipe pin 4's eye to the component's Bodies" swipe_eyes "$P 4" "Root/Component1:1/Bodies"
ui_expect_new "Eye swipe row Root/Component1:1/Bodies: left (hidden above)" "its Bodies folder left"
ui_expect_new "Eye swipe $P 4: hidden " "the swipe ended"
line=$(grep "^Eye swipe $P 4: hidden " "$UI_LOG" | tail -1)
[[ $line == *"; left "* && $line == *"Bodies"* ]] || ui_fail "the swipe did not leave the hidden component's rows: $line"
echo "ok   $line"
expect_line "Bodies shown: F2.b0, F3.b0, F4.b0" "pin 4 hidden"
ui_mark
ui_step "undo (Ctrl+Z)"                  ui_key ctrl+z
expect_line "Bodies shown: F2.b0, F3.b0, F4.b0, F5.b0" "one undo step takes the swipe back"
grep -q "Recompute failed" "$UI_LOG" && ui_fail "a recompute failed"


echo "--- Ctrl+click in a long list keeps the scroll position (mitcad#318)"
ui_stop_app
# Body1..Body60 (F2..F61, all from Sketch1's rectangle) and Plane1 (F62)
# 60 mm above them: more rows than the browser shows at once, Plane1's at
# the bottom.
{
  echo '['
  echo '  {"cmd": "sketch.create"},'
  echo '  {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 30, "height": 20},'
  for i in $(seq 1 60); do
    echo '  {"cmd": "add_feature", "def": {"type": "extrude",'
    echo '    "profiles": [{"sketch": "F1", "region": "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}"}],'
    echo "    \"extent\": {\"type\": \"distance\", \"distance\": $((i % 10 + 1))}, \"operation\": \"new_body\"}},"
  done
  echo '  {"cmd": "add_feature", "def": {"type": "construction_plane",'
  echo '    "definition": {"type": "offset", "plane": "xy", "distance": 60}}}'
  echo ']'
} > "$WORK/many.json"
"$CLI" run "$WORK/many.json" --save "$WORK/many.mitcad" > "$WORK/cli-many.log" 2>&1 ||
  { cat "$WORK/cli-many.log"; ui_fail "mitcad-cli (many bodies)"; }
ui_start_app --open "$WORK/many.mitcad"
ui_step "fit (F6)"                       ui_key F6
# A tree longer than the browser opens folded below the root (mitcad#426):
# Construction, then Bodies are opened (Bodies' place stays where it is).
ui_expect_log "Browser opened folded: " "the long tree opened folded"
ui_sync
ui_step "open Construction"              ui_click_logged "Browser arrow Root/Construction"
ui_step "open Bodies"                    ui_click_logged "Browser arrow Root/Bodies"
ui_expect_log "Browser Root/Bodies/Body1 at" "the rows from the top"
# Plane1's pick place is logged once the camera rests in the laid-out view
# (one logged when the design opened, before the view had its size, is
# 0,0): the last one is a place in the view.
for _ in $(seq 1 50); do
  plane=$(grep -oE "^Datum F62 at [0-9]+,[0-9]+$" "$UI_LOG" | tail -1 | sed "s/.* at //")
  [ -n "$plane" ] && [ "$plane" != "0,0" ] && break
  sleep 0.2
done
[ -n "$plane" ] && [ "$plane" != "0,0" ] || ui_fail "Plane1's place in the view is not logged ('$plane')"
echo "ok   Plane1 in the view at $plane"
ui_place_valid "Browser Root/Construction/Plane1" && ui_fail "every row in sight: nothing to scroll"
echo "ok   Plane1's row is below the rows in sight"
# browser_scroll: where the rows are scrolled to now (BrowserPanel::logLayout).
browser_scroll() { grep -o '^Browser scroll [0-9]*$' "$UI_LOG" | tail -1 | grep -o '[0-9]*$'; }

# A pick in the view scrolls the tree to its row when none is in sight.
ui_mark
ui_step "pick Plane1 in the view"        ui_click_logged "Datum F62"
ui_expect_new "Selected: 1 plane [plane F62]" "Plane1 picked in the view"
ui_expect_new "Browser scrolled to Root/Construction/Plane1" "the tree scrolled to its row"
ui_expect_new "Browser Root/Construction/Plane1 at" "its row in sight"
ui_expect_new "Browser selected: Root/Construction/Plane1" "and selected"

# Body1 at the top, then Body60 below it with Ctrl, scrolled down between.
ui_browser_reveal "Browser Root/Bodies/Body1"
ui_mark
ui_step "click Body1"                    ui_click_logged "Browser Root/Bodies/Body1"
ui_expect_new "Selected: 1 body [body F2.b0]" "Body1 selected"
ui_browser_reveal "Browser Root/Bodies/Body60"
ui_place_valid "Browser Root/Bodies/Body60" || ui_fail "Body60's row cannot be scrolled into sight"
ui_place_valid "Browser Root/Bodies/Body1" && ui_fail "Body1's row is still in sight: scroll further"
before=$(browser_scroll)
[ -n "$before" ] && [ "$before" -gt 0 ] || ui_fail "the rows are not scrolled down ('$before')"
echo "ok   scrolled down to $before, Body1 out of sight"
read -r px py <<< "$(ui_logged_at "Browser Root/Bodies/Body60")"
ui_mark
ui_step "Ctrl+click Body60"              xdotool mousemove "$px" "$py" keydown ctrl click 1 keyup ctrl
ui_expect_new "Selected: 2 bodies" "two bodies selected"
ui_expect_new "body F2.b0" "Body1 still selected"
ui_expect_new "body F61.b0" "and Body60"
ui_expect_new "Browser selected: Root/Bodies/Body1, Root/Bodies/Body60" "both rows selected"
ui_sync
after=$(browser_scroll)
[ "$after" = "$before" ] || ui_fail "Ctrl+click scrolled the tree from $before to $after"
tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -q "Browser scrolled to" && ui_fail "the tree scrolled to a row"
ui_place_valid "Browser Root/Bodies/Body60" || ui_fail "Body60's row left the sight"
echo "ok   the scroll position stays at $after"

echo "--- An eye swipe at the rows' bottom edge scrolls them (mitcad#5167)"
# The rows at their top, so that Body1's eye is clear of the top edge.
for _ in 1 2 3 4 5 6 7 8 9 10; do
  [ "$(browser_scroll)" = 0 ] && break
  ui_browser_wheel up
  ui_sync
done
[ "$(browser_scroll)" = 0 ] || ui_fail "the rows do not scroll back to the top"
read -r ex ey <<< "$(ui_logged_at "Browser eye Root/Bodies/Body1")"
read -r _ screen_height <<< "$(xdotool getdisplaygeometry)"
ui_mark
ui_apart "$ex" "$ey"
xdotool mousemove "$ex" "$ey" mousedown 1
for i in 1 2 3; do
  xdotool mousemove "$ex" $((ey + i * 8))
  sleep 0.08
done
# Held below the rows: they scroll a few steps, then the button goes up.
xdotool mousemove "$ex" $((screen_height - 2))
scrolled=0
for _ in $(seq 1 50); do
  ui_sync
  scrolled=$(browser_scroll)
  [ "${scrolled:-0}" -gt 3 ] && break
  sleep 0.1
done
xdotool mouseup 1
[ "${scrolled:-0}" -gt 3 ] || ui_fail "the rows did not scroll under the swipe ($scrolled)"
ui_expect_new "Eye swipe Root/Bodies/Body1: hidden " "the swipe ended"
line=$(grep "^Eye swipe Root/Bodies/Body1: hidden " "$UI_LOG" | tail -1)
count=$(sed -n 's/^Eye swipe Root\/Bodies\/Body1: hidden \([0-9]*\).*/\1/p' <<< "$line")
[ "${count:-0}" -ge 5 ] || ui_fail "the swipe hid too few rows: $line"
echo "ok   the rows scrolled to $scrolled and the swipe hid $count rows after Body1"
ui_mark
ui_step "undo (Ctrl+Z)"                  ui_key ctrl+z
ui_expect_new "Undo: Hide " "the scrolled swipe is one undo step"
ui_expect_new "Bodies shown: F2.b0, F3.b0, F4.b0, F5.b0, F6.b0, F7.b0" "the bodies it hid shown again"
grep -q "Recompute failed" "$UI_LOG" && ui_fail "a recompute failed"

ui_finish "UI browser test"
