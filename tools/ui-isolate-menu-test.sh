#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/MainWindowContextMenu.cpp app/browser app/MainWindow.cpp app/MainWindowVisibility.cpp tools/cli
# Isolate and Unisolate in the view's context menu (mitcad#3097, GitHub
# mitcad/Mitcad#965) through the real UI, on a design with a body of the
# root (Body1, F2.b0) and a component placed twice, Component1:1 (O1) and
# Component1:2 (O2), their body F3.b0:
#   - Nothing isolated, a right-click on a face of the body in O1
#     offers Isolate and no Unisolate; Isolate shows that body in O1 alone.
#     Isolated, the menu offers both; over empty space Unisolate alone,
#     which shows everything again.
#   - Two faces of two bodies selected: Isolate isolates both, one undo
#     step takes it back.
#   - Body1 hidden by its light bulb, the body in O2 selected whole by its
#     Browser row: the right-click keeps it, Isolate shows it in O2 alone,
#     Unisolate shows the others but leaves Body1 hidden.
#   - Floating: Isolate and Unisolate from a face's menu.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-isolate-menu-test.sh

source "$(dirname "$0")/ui-test-lib.sh"

ROOT=$(cd "$(dirname "$0")/.." && pwd)
CLI=${UI_CLI:-$(dirname "$UI_APP")/../tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "${TMPDIR:-$ROOT/build}/ui-isolate-menu.XXXXXX") || exit 2
FILE=$WORK/design.mitcad
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT

R='r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}'
# Sketch1 (F1) 30 x 20, Extrude1 (F2) 10 up: Body1 (F2.b0) in the root.
# Extrude2 (F3) 4 down as a new component: Component1:1 (O1, F3.b0) moved
# 40 mm along X, copied 50 mm along Y as Component1:2 (O2).
cat > "$WORK/model.json" << EOF
[
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 30, "height": 20},
  {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": "$R"}],
    "extent": {"type": "distance", "distance": 10}, "operation": "new_body"}},
  {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": "$R"}],
    "extent": {"type": "distance", "distance": -4}, "operation": "new_component"}},
  {"cmd": "set_occurrence_transform", "occurrence": "Component1:1", "transform": {"translation": [40, 0, 0]}},
  {"cmd": "copy_occurrence", "occurrence": "Component1:1", "transform": {"translation": [40, 50, 0]}}
]
EOF
"$CLI" run "$WORK/model.json" --save "$FILE" > "$WORK/cli.log" 2>&1 || { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; }

ALL="F2.b0, F3.b0 in O1, F3.b0 in O2"

# expect_shown "bodies" description: the view's last "Bodies shown" line is
# exactly that.
expect_shown() {
  local line i
  for i in $(seq 1 60); do
    ui_sync
    line=$(grep "^Bodies shown: " "$UI_LOG" | tail -1)
    [ "$line" = "Bodies shown: $1" ] && { echo "ok   $2 ($line)"; return; }
    ui_poll_pause "$i"
  done
  ui_fail "$2: '$line', not 'Bodies shown: $1'"
}

# menu_entries: the entries of the context menu logged last, one a line.
menu_entries() {
  grep "Context menu: " "$UI_LOG" | tail -1 | sed 's/.*Context menu: //' | sed 's/ | /\n/g'
}

# expect_menu "Isolate" yes|no description: whether the context menu just
# opened has that entry.
expect_menu() {
  ui_expect_new "Context menu: " "the context menu opened"
  if menu_entries | grep -qxF "$1"; then
    [ "$2" = yes ] || ui_fail "$3: '$1' is in the menu: $(menu_entries | paste -sd '|')"
  else
    [ "$2" = no ] || ui_fail "$3: '$1' is not in the menu: $(menu_entries | paste -sd '|')"
  fi
  echo "ok   $3"
}

# isolated_line "text": the last "Isolated ..." line is exactly that.
isolated_line() {
  local line
  ui_expect_new "Isolated " "isolated"
  line=$(grep "^Isolated " "$UI_LOG" | tail -1)
  [ "$line" = "$1" ] || ui_fail "'$line', not '$1'"
  echo "ok   $line"
}

# empty_space_menu: the selection cleared, a right-click over empty space
# (top left of the view, above the fitted model; the orientation cube is
# in the top right corner and has a menu of its own). The point is taken
# in the room the cards over the view leave free, where the fit put the
# model (mitcad#5991). The view's menu (Command Search) without Set Orbit
# Center Here, which is offered only over the model.
empty_space_menu() {
  ui_step "Escape (clear the selection)"   ui_key Escape
  ui_mark
  UI_VIEW_FREE=1 ui_step "right-click empty space" ui_view_click 8 10 3
  expect_menu "Command Search" yes "the view's context menu, not the orientation cube's"
  expect_menu "Set Orbit Center Here" no "the right-click is over empty space"
}

echo "=== Isolate and Unisolate in the default layout"
ui_start_display
ui_start_app --open "$FILE"
ui_step "fit (F6)"                         ui_key F6
expect_shown "$ALL" "everything shown"
ui_expect_log "Browser Root/Component1:2/Bodies/Body2 at" "the browser lists Body2 in Component1:2"

echo "--- Set All to Transparent on the root's row: every body see-through, then as before"
ui_mark
ui_step "right-click the root's row"      ui_click_logged "Browser Root" 3
ui_expect_new "Context menu: " "the root's menu"
ui_step "Set All to Transparent"          ui_menu_choose "Set All to Transparent"
ui_expect_new "Set All to Transparent on: design" "checked on the root"
ui_expect_new "View transparent bodies: F2.b0, F3.b0@O1, F3.b0@O2" "every body drawn see-through"
ui_step "Escape (clear the selection)"    ui_key Escape
ui_mark
ui_step "right-click the root's row"      ui_click_logged "Browser Root" 3
ui_expect_new "Context menu checked: Set All to Transparent" "checked on the menu opened again"
ui_step "Set All to Transparent"          ui_menu_choose "Set All to Transparent"
ui_expect_new "Set All to Transparent off: design" "unchecked"
ui_expect_new "View transparent bodies: none" "every body as before"
ui_step "Escape (clear the selection)"    ui_key Escape

echo "--- Hide All and Show All on the root's row"
ui_mark
ui_step "right-click the root's row"      ui_click_logged "Browser Root" 3
ui_step "Hide All"                        ui_menu_choose "Hide All"
ui_expect_new "All Root: hidden (3)" "the root body and both components hidden"
ui_mark
ui_step "right-click the root's row"      ui_click_logged "Browser Root" 3
ui_step "Show All"                        ui_menu_choose "Show All"
ui_expect_new "All Root: shown (3)" "shown again"
expect_shown "$ALL" "everything shown again"

echo "--- Nothing isolated: Isolate on a face, no Unisolate"
ui_mark
ui_step "right-click Body2 in Component1:1" ui_click_logged "Body F3.b0 in O1" 3
expect_menu "Isolate" yes "the menu offers Isolate"
expect_menu "Unisolate" no "and no Unisolate: nothing is isolated"
ui_mark
ui_step "Isolate"                          ui_menu_choose "Isolate"
isolated_line "Isolated body F3.b0 in O1"
expect_shown "F3.b0 in O1" "the body in the occurrence picked shown alone"

echo "--- Isolated: both entries on a face, Unisolate alone over empty space"
ui_mark
ui_step "right-click Body2 in Component1:1" ui_click_logged "Body F3.b0 in O1" 3
expect_menu "Isolate" yes "Isolate still offered"
expect_menu "Unisolate" yes "Unisolate offered while isolated"
ui_step "Escape (close the menu)"          ui_key Escape
empty_space_menu
expect_menu "Unisolate" yes "over empty space: Unisolate"
expect_menu "Isolate" no "and no Isolate: nothing selected"
ui_mark
ui_step "Unisolate"                        ui_menu_choose "Unisolate"
ui_expect_new "Unisolated" "unisolated"
expect_shown "$ALL" "everything shown again"
empty_space_menu
expect_menu "Unisolate" no "nothing isolated: no Unisolate over empty space"
ui_step "Escape (close the menu)"          ui_key Escape

echo "--- Two bodies selected: Isolate isolates both, one undo step"
ui_mark
ui_step "click Body1"                      ui_click_logged "Body F2.b0"
ui_step "Ctrl+click Body2 in Component1:1" xdotool mousemove $(ui_logged_at "Body F3.b0 in O1") keydown ctrl click 1 keyup ctrl
ui_step "right-click Body2 in Component1:1" ui_click_logged "Body F3.b0 in O1" 3
ui_expect_new "Context menu Hide: Hide 2 Bodies" "both faces kept selected"
expect_menu "Isolate" yes "the menu offers Isolate for both"
ui_mark
ui_step "Isolate"                          ui_menu_choose "Isolate"
isolated_line "Isolated body F2.b0, body F3.b0 in O1"
expect_shown "F2.b0, F3.b0 in O1" "both bodies shown, Component1:2 not"
ui_mark
ui_step "undo (Ctrl+Z)"                    ui_key ctrl+z
ui_expect_new "Undo: Isolate 2 items" "one undo step"
expect_shown "$ALL" "everything shown"

echo "--- A body hidden by its light bulb stays hidden after Unisolate"
ui_step "Escape (clear the selection)"     ui_key Escape
ui_mark
ui_step "right-click Body1"                ui_click_logged "Body F2.b0" 3
ui_step "Hide Body"                        ui_menu_choose "Hide Body"
ui_expect_new "Hid body Body1" "Body1's light bulb off"
expect_shown "F3.b0 in O1, F3.b0 in O2" "Body1 hidden"
ui_mark
ui_step "click Body2's row in Component1:2" ui_click_logged "Browser Root/Component1:2/Bodies/Body2"
ui_expect_new "Browser selected: " "the body selected whole"
ui_mark
ui_step "right-click Body2 in Component1:2" ui_click_logged "Body F3.b0 in O2" 3
expect_menu "Isolate" yes "the whole body's menu offers Isolate"
ui_mark
ui_step "Isolate"                          ui_menu_choose "Isolate"
isolated_line "Isolated body F3.b0 in O2"
expect_shown "F3.b0 in O2" "the body in O2 shown alone"
empty_space_menu
ui_mark
ui_step "Unisolate"                        ui_menu_choose "Unisolate"
ui_expect_new "Unisolated" "unisolated"
expect_shown "F3.b0 in O1, F3.b0 in O2" "both occurrences shown, Body1 still hidden"
ui_stop_app

echo "=== Floating"
ui_start_app --open "$FILE" --chrome=floating
ui_step "fit (F6)"                         ui_key F6
expect_shown "$ALL" "Floating: everything shown"
# The body in O1, in the middle of the view: with a face selected, the
# selection card floats over the view's right side, where the body in O2
# is, and a right-click there is the card's.
ui_mark
ui_step "right-click Body2 in Component1:1" ui_click_logged "Body F3.b0 in O1" 3
expect_menu "Isolate" yes "Floating: Isolate offered"
expect_menu "Unisolate" no "Floating: no Unisolate"
ui_mark
ui_step "Isolate"                          ui_menu_choose "Isolate"
isolated_line "Isolated body F3.b0 in O1"
expect_shown "F3.b0 in O1" "Floating: the body in O1 shown alone"
ui_mark
ui_step "right-click Body2 in Component1:1" ui_click_logged "Body F3.b0 in O1" 3
expect_menu "Unisolate" yes "Floating: Unisolate offered"
ui_mark
ui_step "Unisolate"                        ui_menu_choose "Unisolate"
ui_expect_new "Unisolated" "Floating: unisolated"
expect_shown "$ALL" "Floating: everything shown again"

grep -q "Recompute failed" "$UI_LOG" && ui_fail "a recompute failed"
ui_finish "UI isolate menu"
