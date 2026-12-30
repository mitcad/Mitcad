#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/browser/BrowserPanel.cpp app/browser/BrowserPanel.hpp app/browser/EyeSwipe.cpp app/browser/EyeSwipe.hpp
# check-all sources: app/browser/BrowserEyeSwipe.cpp app/browser/BrowserController.cpp app/MainWindowVisibility.cpp tools/cli
# The Browser's eye swipe (mitcad#5167, GitHub mitcad/Mitcad#1700) through the
# real UI, on two designs mitcad-cli makes. It passes only rows of the first
# row's type under the same parent row (mitcad#6255, GitHub
# mitcad/Mitcad#1855); the first design has three boxes (F1-F3, Body1-Body3)
# and three sketches (F4-F6) in the root, and two components with a box
# each (F7 in O1, F8 in O2), the last one with empty components inside, so
# that the design has more rows than fit in either layout (mitcad#7613).
# Each swipe goes from its first row's eye down to the last component's:
#   - From Body1 only the root's bodies are hidden, one undo step (Hide
#     Bodies); the sketches, the components and their rows are not passed,
#     and no row is reported as left.
#   - From Sketch1 only the root's sketches.
#   - From Origin, Origin alone.
#   - From the first component, both components; not the rows inside them.
# The swipe itself, on the second design's four pins in the root's Bodies
# folder and a placed component:
#   - A press on pin 1's eye dragged to pin 4's hides the four, one press
#     logged, the selection unchanged, one undo step (Hide Bodies); rows of
#     mixed states all end hidden.
#   - Esc during a swipe (up) takes every row back, and Redo then changes no
#     row (mitcad#5186); rows dimmed by Isolate are left as they are.
# A swipe that scrolls the rows is in tools/ui-browser-long-list-test.sh.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-browser-eye-swipe-group-test.sh

source "$(dirname "$0")/ui-test-lib.sh"

ROOT=$(cd "$(dirname "$0")/.." && pwd)
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "${TMPDIR:-$ROOT/build}/ui-browser-eye-swipe-group.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT

# expect_line "line" description: that whole line logged since the mark.
expect_line() {
  local _
  for _ in $(seq 1 50); do
    grep -qxF -- "$1" < <(tail -n +$((UI_MARK + 1)) "$UI_LOG") && { echo "ok   $2"; return; }
    sleep 0.2
  done
  ui_fail "$2: '$1' not logged since the mark"
}

# expect_shown bodies sketches description: what the view shows now, by the
# last line of each kind (each is logged when it changes).
expect_shown() {
  local bodies sketches _
  for _ in $(seq 1 50); do
    bodies=$(grep "^Bodies shown: " "$UI_LOG" | tail -1)
    sketches=$(grep "^Sketches shown: " "$UI_LOG" | tail -1)
    [ "$bodies" = "Bodies shown: $1" ] && [ "$sketches" = "Sketches shown: $2" ] && { echo "ok   $3"; return; }
    sleep 0.2
  done
  ui_fail "$3: '$bodies', '$sketches'"
}

# expect_others path...: each of those rows passed as another group's, and no
# row reported as left (the swipe has ended).
expect_others() {
  local path
  for path in "$@"; do
    expect_line "Eye swipe row $path: other group" "$path is not of the swipe's group"
  done
  ui_sync
  tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep "^Eye swipe row .*: left (" && ui_fail "a row was reported as left"
  tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep "Some rows were left as they are" && ui_fail "the notice of rows left was shown"
  echo "ok   no row reported as left"
}

# open_row row child: the folded row opened by its arrow; its child's eye
# is in sight then.
open_row() {
  ui_mark
  ui_step "open $1"                      ui_click_logged "Browser arrow $1"
  ui_expect_new "Browser eye $2 at" "$1 is open"
}

{
  echo '['
  for i in 0 1 2; do
    echo "  {\"cmd\": \"add_feature\", \"def\": {\"type\": \"box\", \"plane\": \"xy\", \"corner\": [$((i * 30)), 0], \"length\": 20,"
    echo '    "width": 20, "height": 10, "operation": "new_body"}},'
  done
  for i in 0 1 2; do
    echo '  {"cmd": "sketch.create", "plane": "xy"},'
    echo "  {\"cmd\": \"sketch.add_rectangle\", \"sketch\": \"F$((i + 4))\", \"corner\": [$((i * 30)), 30], \"width\": 20, \"height\": 10},"
  done
  echo '  {"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [0, 60], "length": 20,'
  echo '    "width": 20, "height": 10, "operation": "new_component"}},'
  echo '  {"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [30, 60], "length": 20,'
  echo '    "width": 20, "height": 10, "operation": "new_component"}},'
  # Each is made inside the one before it, which is active then.
  echo '  {"cmd": "activate_component", "component": "Component2"},'
  for i in 1 2 3 4; do
    echo "  {\"cmd\": \"create_component\", \"name\": \"Inner$i\"},"
  done
  echo '  {"cmd": "activate_component", "component": "Root"}'
  echo ']'
} > "$WORK/model.json"
"$CLI" run "$WORK/model.json" --save "$WORK/group.mitcad" > "$WORK/cli.log" 2>&1 ||
  { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; }

BODIES="F1.b0, F2.b0, F3.b0, F7.b0 in O1, F8.b0 in O2"
SKETCHES="F4, F5, F6"
FIRST="Root/Component1:1"
LAST="Root/Component2:1"

ui_start_display
ui_start_app --open "$WORK/group.mitcad"
ui_step "fit (F6)"                       ui_key F6
expect_shown "$BODIES" "$SKETCHES" "every body and sketch shown"
# Its rows do not fit (24 or more; the Floating Browser shows 20): the
# design opens folded below the root (mitcad#426). The rows the swipes pass
# are opened again, 16 in all; the last component, with the empty ones in
# it, and the first one's Bodies folder stay folded.
ui_expect_log "Browser opened folded: " "the design opens folded"
open_row Root/Bodies Root/Bodies/Body1
open_row Root/Sketches Root/Sketches/Sketch1
open_row "$FIRST" "$FIRST/Bodies"
for path in Root/Origin Root/Bodies/Body1 Root/Sketches/Sketch1 "$FIRST" "$LAST"; do
  ui_place_valid "Browser eye $path" || ui_fail "$path's eye is not in sight with the rows open"
done
echo "ok   every swipe's first and last eye in sight"

echo "--- From a body: the bodies of its folder"
ui_mark
ui_step "swipe Body1's eye to the last component's" ui_drag_logged "Browser eye Root/Bodies/Body1" "Browser eye $LAST"
expect_line "Eye swipe Root/Bodies/Body1: hidden 2 (Body2, Body3)" "only the root's bodies hidden"
expect_others Root/Sketches Root/Sketches/Sketch1 Root/Sketches/Sketch3 "$FIRST" "$FIRST/Bodies" "$LAST"
expect_shown "F7.b0 in O1, F8.b0 in O2" "$SKETCHES" "the components' bodies and the sketches still shown"
ui_mark
ui_step "undo (Ctrl+Z)"                  ui_key ctrl+z
ui_expect_new "Undo: Hide Bodies" "one undo step"
expect_shown "$BODIES" "$SKETCHES" "every body shown again"

echo "--- From a sketch: the sketches of its folder"
ui_mark
ui_step "swipe Sketch1's eye to the last component's" ui_drag_logged "Browser eye Root/Sketches/Sketch1" "Browser eye $LAST"
expect_line "Eye swipe Root/Sketches/Sketch1: hidden 2 (Sketch2, Sketch3)" "only the root's sketches hidden"
expect_others "$FIRST" "$FIRST/Bodies" "$LAST"
expect_shown "$BODIES" "none" "every body still shown"
ui_mark
ui_step "undo (Ctrl+Z)"                  ui_key ctrl+z
ui_expect_new "Undo: Hide Selection" "one undo step"
expect_shown "$BODIES" "$SKETCHES" "every sketch shown again"

echo "--- From Origin: Origin alone"
ui_mark
ui_step "show the origin"                ui_click_logged "Browser eye Root/Origin"
ui_expect_new "Visibility Root/Origin: shown" "the origin shown, so that the swipe hides"
ui_mark
ui_step "swipe Origin's eye to the last component's" ui_drag_logged "Browser eye Root/Origin" "Browser eye $LAST"
expect_line "Eye swipe Root/Origin: hidden 0" "only Origin hidden"
expect_others Root/Bodies Root/Bodies/Body1 Root/Sketches Root/Sketches/Sketch1 "$FIRST" "$LAST"
expect_shown "$BODIES" "$SKETCHES" "every body and sketch still shown"

echo "--- From a component: the components beside it"
ui_mark
ui_step "swipe the first component's eye to the last one's" ui_drag_logged "Browser eye $FIRST" "Browser eye $LAST"
expect_line "Eye swipe $FIRST: hidden 1 (Component2:1)" "both components hidden"
expect_others "$FIRST/Bodies"
expect_shown "F1.b0, F2.b0, F3.b0" "$SKETCHES" "the root's bodies and sketches still shown"
ui_mark
ui_step "undo (Ctrl+Z)"                  ui_key ctrl+z
ui_expect_new "Undo: Hide Components" "one undo step"
expect_shown "$BODIES" "$SKETCHES" "both components shown again"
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
ui_expect_none "Eye swipe $P 4: hidden" "the release after Esc changes nothing"
# Redo right after the Esc (mitcad#5186): the swipe's steps were dropped,
# not kept for Redo, so no row changes (before, Redo hid pin 4 again).
ui_mark
ui_step "redo (Ctrl+Y)"                  ui_key ctrl+y
ui_sync
ui_expect_none -E "^Redo: ." "Redo after Esc redoes no step of the cancelled swipe"
grep -qvxF -- "$PINS" < <(tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep "^Bodies shown: ") &&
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
grep -q "Recompute failed" "$UI_LOG" && ui_fail "a recompute failed"

ui_finish "UI Browser eye swipe group test"
