#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/browser/BrowserPanel.cpp app/browser/BrowserPanel.hpp app/browser/EyeSwipe.cpp app/browser/EyeSwipe.hpp
# check-all sources: app/browser/BrowserEyeSwipe.cpp app/browser/BrowserController.cpp app/MainWindowVisibility.cpp tools/cli
# The Browser's eye swipe passes only rows of the first row's type under
# the same parent row (mitcad#6255, GitHub mitcad/Mitcad#1855), through the
# real UI, on a design mitcad-cli makes: three boxes (F1-F3, Body1-Body3)
# and three sketches (F4-F6) in the root, and two components with a box
# each (F7 in O1, F8 in O2). Each swipe goes from its first row's eye down
# to the last component's:
#   - From Body1 only the root's bodies are hidden, one undo step (Hide
#     Bodies); the sketches, the components and their rows are not passed,
#     and no row is reported as left.
#   - From Sketch1 only the root's sketches.
#   - From Origin, Origin alone.
#   - From the first component, both components; not the rows inside them.
# The swipe itself (mixed states, Esc, Isolate, scrolling) is in
# tools/ui-browser-test.sh.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-browser-eye-swipe-group-test.sh

source "$(dirname "$0")/ui-test-lib.sh"

ROOT=$(cd "$(dirname "$0")/.." && pwd)
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "$ROOT/build/ui-browser-eye-swipe-group.XXXXXX")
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
  echo '    "width": 20, "height": 10, "operation": "new_component"}}'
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
# Its 20 rows do not fit: the design opens folded below the root
# (mitcad#426). The rows the swipes pass are opened again, 16 in all; the
# last component and the first one's Bodies folder stay folded.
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

ui_finish "UI Browser eye swipe group test"
