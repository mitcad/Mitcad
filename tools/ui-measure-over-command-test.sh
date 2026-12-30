#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/browser/BrowserController.cpp app/MainWindowOverCommand.cpp app/MainWindowVisibility.cpp
# check-all sources: app/MainWindow.cpp app/framework/CommandSession.cpp app/framework/CommandSessionVisibility.cpp
# check-all sources: app/commands/InspectCommands.cpp core/model/src/document/display.rs tools/cli
# Browser Isolate and Measure while Extrude's panel is open (mitcad#2769,
# GitHub mitcad/Mitcad#823) through the real UI, on three components side by
# side (Component1:1, Component2:1, Component3:1; occurrences O1, O2, O3;
# bodies F2.b0, F4.b0, F6.b0, each 20 x 20 x 10) and a free 10 x 10 square
# in Component1 (Sketch F7) that Extrude takes:
#   - Component3:1 hidden by its own eye first.
#   - Extrude of the square, 10 mm: Isolate from Component1:1's Browser row
#     takes Component2:1 out of the view and the preview; Unisolate shows
#     it again, Component3:1 stays hidden by its own eye.
#   - Measure (I) opens over Extrude, which waits set aside; its panel says
#     what it measures; its own picks (Body1's top face and a bottom
#     vertex) give the distance 10. Extrude (E) and Undo do nothing
#     meanwhile. Isolate from the Browser works with Measure open:
#     Component2's faces are no longer pick places. Pan, orbit, zoom and Fit
#     keep Measure open.
#   - Close brings Extrude back with its inputs: its preview computed again
#     for what is shown, OK adds the 10 mm body (1000 mm3).
#   - Undo then takes back the extrusion, the Isolate, the Unisolate and the
#     Isolate one by one, and then Component3:1's eye: Measure added no
#     undo step.
#   - Measure again over Extrude, closed with Esc: Extrude comes back, and
#     its own Esc cancels it.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-measure-over-command-test.sh [screenshot.png]

source "$(dirname "$0")/ui-test-lib.sh"

SHOT=${1:-}
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
ROOT=$(cd "$(dirname "$0")/.." && pwd)
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "${TMPDIR:-$ROOT/build}/ui-measure-over-command.XXXXXX") || exit 2
FILE=$WORK/three.mitcad
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT

R='r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}'
# Three 20 x 20 squares 40 mm apart, each extruded 10 up as a new
# component: Sketch1 (F1) and Extrude1 (F2, Component1), Sketch2 (F3) and
# Extrude2 (F4, Component2), Sketch3 (F5) and Extrude3 (F6, Component3).
# Then, in Component1, Sketch F7: a 10 x 10 square beside its block.
cat > "$WORK/three.json" << EOF
[
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 20, "height": 20},
  {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": "$R"}],
    "extent": {"type": "distance", "distance": 10}, "operation": "new_component"}},
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_rectangle", "sketch": "F3", "corner": [40, 0], "width": 20, "height": 20},
  {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F3", "region": "$R"}],
    "extent": {"type": "distance", "distance": 10}, "operation": "new_component"}},
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_rectangle", "sketch": "F5", "corner": [80, 0], "width": 20, "height": 20},
  {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F5", "region": "$R"}],
    "extent": {"type": "distance", "distance": 10}, "operation": "new_component"}},
  {"cmd": "activate_component", "component": "Component1"},
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_rectangle", "sketch": "F7", "corner": [0, 40], "width": 10, "height": 10}
]
EOF
"$CLI" run "$WORK/three.json" --save "$FILE" > "$WORK/cli.log" 2>&1 || { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; }

# since_mark "text": whether a line logged after the mark has the text.
since_mark() { tail -n +$((${UI_MARK:-0} + 1)) "$UI_LOG" | grep -qF -- "$1"; }

# expect_none "text" description: no line since the mark has the text.
expect_none() {
  ui_sync
  since_mark "$1" && ui_fail "$2: '$1' logged"
  echo "ok   $2"
}

# last_line "prefix": the last line logged that has the text.
last_line() { grep -F -- "$1" "$UI_LOG" | tail -1; }

# expect_shown "O1 O2" description: the view's last "Bodies shown" line
# lists the bodies of exactly these occurrences.
expect_shown() {
  ui_sync
  local line wanted occurrence
  line=$(grep -F "Bodies shown: " "$UI_LOG" | tail -1)
  for occurrence in O1 O2 O3; do
    wanted=0
    case " $1 " in *" $occurrence "*) wanted=1 ;; esac
    if grep -qF " in $occurrence" <<< "$line"; then
      [ "$wanted" = 1 ] || ui_fail "$2: $occurrence is shown ($line)"
    else
      [ "$wanted" = 0 ] || ui_fail "$2: $occurrence is not shown ($line)"
    fi
  done
  echo "ok   $2"
}

# row_action "Isolate" "during": the entry of Component1:1's Browser row
# menu, logged with what runs ("Isolated ... (during Extrude)").
row_action() {
  ui_mark
  ui_step "right-click Component1:1"     ui_click_logged "Browser Root/Component1:1" 3
  ui_step "choose $1"                    ui_menu_choose "$1"
}

# extrude_square: Extrude of the newest free profile (the square in
# Component1), 10 mm typed, its preview computed.
extrude_square() {
  ui_mark
  ui_step "extrude (E)"                  ui_key e
  ui_expect_new "Command Extrude started" "Extrude started"
  ui_step "distance 10 mm"               ui_type_in "Panel Extrude input distance" "10 mm"
  ui_expect_new "Preview Extrude: ok" "the square's preview computed"
}

ui_start_display
ui_start_app --open "$FILE"
ui_step "fit (F6)"                       ui_key F6
ui_expect_log "Bodies shown: " "the bodies shown"
expect_shown "O1 O2 O3" "all three components shown"

echo "--- Component3:1 hidden by its own eye"
ui_mark
ui_step "hide Component3:1"              ui_click_logged "Browser eye Root/Component3:1"
ui_expect_new "Visibility Root/Component3:1: hidden" "Component3:1 hidden by its light bulb"
expect_shown "O1 O2" "Component3:1 hidden"

echo "--- Extrude: Isolate and Unisolate from the Browser"
extrude_square
row_action "Isolate"
ui_expect_new "Isolated component " "Isolate ran"
ui_expect_new "(during Extrude)" "during Extrude"
expect_shown "O1" "only Component1:1 shown"
ui_expect_new "Preview bodies: " "the preview drawn again"
last_line "Preview bodies: " | grep -qF "F4.b0" && ui_fail "the preview still draws Component2's body"
echo "ok   the preview without Component2's body"
expect_none "Command Extrude cancelled" "Extrude stays open"
row_action "Unisolate"
ui_expect_new "Unisolated (during Extrude)" "Unisolate ran during Extrude"
expect_shown "O1 O2" "Component2:1 shown again, Component3:1 still hidden by its own eye"
ui_expect_new "Preview bodies: " "the preview drawn again"
last_line "Preview bodies: " | grep -qF "F4.b0" || ui_fail "the preview lost Component2's body"
echo "ok   the preview with Component2's body again"

echo "--- Measure over Extrude"
ui_mark
ui_step "measure (I)"                    ui_key i
ui_expect_new "Measure opens over Extrude, which waits set aside" "Measure opens over Extrude"
ui_expect_new "Extrude set aside while Measure is open" "Extrude set aside"
ui_expect_new "Command Measure started" "Measure started"
ui_expect_new "Panel Measure notice: Measures the design as it is, without the preview of Extrude." \
  "the panel says what it measures"
ui_expect_new "Pick places:" "Measure's picks"
ui_sync
start=$(grep -n "Pick places:" "$UI_LOG" | tail -1 | cut -d: -f1)
tail -n +"$start" "$UI_LOG" | grep -qF "Pick face F4.b0/" || ui_fail "Component2's faces are not picked before Isolate"
echo "ok   Component2's faces are picked"

echo "--- Isolate with Measure open: Component2's faces no longer picked"
row_action "Isolate"
ui_expect_new "(during Measure)" "Isolate ran during Measure"
expect_shown "O1" "only Component1:1 shown"
ui_expect_new "Pick places:" "Measure's picks again"
ui_sync
start=$(grep -n "Pick places:" "$UI_LOG" | tail -1 | cut -d: -f1)
tail -n +"$start" "$UI_LOG" | grep -qF "Pick face F4.b0/" && ui_fail "Component2's faces are still picked"
echo "ok   Component2's faces are no longer picked"
expect_none "Command Measure cancelled" "Measure stays open"

echo "--- Measure's own picks: a distance"
ui_step "pick Body1's top face"          ui_click_pick "face F2.b0/F2:end($R)"
ui_expect_new "Inspect Measure: area 400" "its area"
ui_step "pick a bottom vertex"           ui_click_pick "vertex F2.b0/V{F2:side(c1[c4,c2])|F2:side(c2[c1,c3])|F2:start("
ui_expect_new "distance 10" "the top is 10 mm above it"

echo "--- Conflicting commands wait while Measure is open over Extrude"
ui_mark
ui_step "extrude (E)"                    ui_key e
ui_step "undo (Ctrl+Z)"                  ui_key ctrl+z
expect_none "Command Extrude started" "no other Extrude starts"
expect_none "Undo: " "Undo does nothing"
expect_none "Command Measure cancelled" "Measure stays open"

echo "--- Pan, orbit, zoom and Fit keep Measure open"
ui_mark
ui_step "middle drag"                    ui_view_drag 2 50 50 44 56
xdotool keydown shift
ui_step "Shift + middle drag"            ui_view_drag 2 50 50 40 60
xdotool keyup shift
ui_step "zoom (wheel)"                   xdotool mousemove $(ui_view_at 50 50) click 4
ui_expect_new "Camera direction" "the view turned" 8
ui_step "fit (F6)"                       ui_key F6
expect_none "Command Measure cancelled" "Measure stays open"
expect_none "Closed Measure" "Measure stays open"
[ -n "$SHOT" ] && ui_capture "$SHOT"

echo "--- Close: Extrude back with its inputs"
ui_mark
ui_step "close (Enter)"                  ui_key Return
ui_expect_new "Closed Measure" "Measure closed"
ui_expect_new "Extrude resumed" "Extrude resumed"
ui_expect_new "Extrude back after Measure, with its inputs" "Extrude's panel back"
ui_expect_new "Preview Extrude: ok" "its preview computed again for what is shown"
ui_expect_new "Preview bodies: " "the preview drawn again"
last_line "Preview bodies: " | grep -qF "F4.b0" && ui_fail "the preview draws Component2's body"
echo "ok   the preview without Component2's body"
expect_none "Command Extrude cancelled" "Extrude still open"

echo "--- OK: the 10 mm body; each visibility change an undo step of its own"
ui_mark
ui_step "OK (Enter)"                     ui_key Return
ui_expect_new "Added Extrude as F" "the extrusion added"
ui_expect_volume "New body [A-Za-z0-9]* (F[0-9]*\.b0): volume \([0-9.]*\) mm3" 1000 \
  "the 10 x 10 square extruded 10 mm, as typed before Measure"
ui_mark
ui_step "undo (Ctrl+Z)"                  ui_key ctrl+z
ui_expect_new "Undo: Add Extrude" "the first undo takes the extrusion back"
ui_mark
ui_step "undo (Ctrl+Z)"                  ui_key ctrl+z
ui_expect_new "Undo: Isolate an item" "the next the Isolate made with Measure open"
expect_shown "O1 O2" "Component2:1 shown again"
ui_mark
ui_step "undo (Ctrl+Z)"                  ui_key ctrl+z
ui_expect_new "Undo: Unisolate" "the next the Unisolate"
expect_shown "O1" "isolated again"
ui_mark
ui_step "undo (Ctrl+Z)"                  ui_key ctrl+z
ui_expect_new "Undo: Isolate an item" "the next the first Isolate"
expect_shown "O1 O2" "Component2:1 shown again"
ui_mark
ui_step "undo (Ctrl+Z)"                  ui_key ctrl+z
ui_expect_new "Undo: Hide Component3:1" "then Component3:1's eye: Measure made no undo step"
expect_shown "O1 O2 O3" "all three shown"

echo "--- Eyes during Extrude and Measure; Measure closed with Esc, then Extrude's own Esc"
extrude_square
ui_mark
ui_step "hide Component2:1"              ui_click_logged "Browser eye Root/Component2:1"
ui_expect_new "Visibility Root/Component2:1: hidden (during Extrude)" "Component2:1 hidden during Extrude"
expect_shown "O1 O3" "Component2:1 hidden"
ui_mark
ui_step "measure (I)"                    ui_key i
ui_expect_new "Command Measure started" "Measure started over Extrude"
ui_mark
ui_step "show Component2:1"              ui_click_logged "Browser eye Root/Component2:1"
ui_expect_new "Visibility Root/Component2:1: shown (during Measure)" "Component2:1 shown with Measure open"
expect_shown "O1 O2 O3" "all three shown"
ui_mark
ui_step "close (Esc)"                    ui_key Escape
ui_expect_new "Command Measure cancelled" "Measure closed"
ui_expect_new "Extrude back after Measure, with its inputs" "Extrude's panel back"
expect_none "Command Extrude cancelled" "Extrude still open"
ui_mark
ui_step "cancel (Esc)"                   ui_key Escape
ui_expect_new "Command Extrude cancelled" "Extrude cancelled by its own Esc"
expect_shown "O1 O2 O3" "the eyes kept as set"
ui_mark
ui_step "undo (Ctrl+Z)"                  ui_key ctrl+z
ui_expect_new "Undo: Show Component2:1" "the eye clicked with Measure open is an undo step of its own"
ui_mark
ui_step "undo (Ctrl+Z)"                  ui_key ctrl+z
ui_expect_new "Undo: Hide Component2:1" "and the one clicked during Extrude"
grep -q "Recompute failed" "$UI_LOG" && ui_fail "a recompute failed"

ui_finish "UI Measure over a command test"
