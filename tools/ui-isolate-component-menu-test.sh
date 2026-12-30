#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/MainWindowContextMenu.cpp app/browser app/MainWindow.cpp app/MainWindowVisibility.cpp tools/cli
# Isolate Component in the view's context menu (mitcad#3400): the occurrence
# a face, edge, vertex or body lies in, isolated from a pick in the view as
# its Browser row isolates it. The design: Part (C1) placed twice, Part:1
# (O1) and Part:2 (O3), with two bodies of its own (F2.b0, F4.b0) and a
# component Pin (C2) placed in it, Pin:1 (O1/O2 and O3/O2) with its body
# F6.b0; a body of the root, F8.b0.
#   - A face of Part's first body in Part:1 offers Isolate and
#     Isolate Component; Isolate shows that body alone, Isolate Component
#     Part:1 with both its bodies and Pin's, Part:2 and the root's body
#     left out. Unisolate shows everything again.
#   - A face of Pin's body in Part:1: Isolate Component isolates Pin:1 in
#     Part:1 alone (its full path), not the Pin in Part:2.
#   - The root's body offers Isolate and no Isolate Component; faces in
#     Part:1 and Part:2 selected together offer none either.
#   - A body of Part hidden by its light bulb: Isolate Component leaves it
#     hidden, Unisolate shows the rest again and keeps it hidden.
#   - Floating: Isolate Component and Unisolate from a face's menu.
#   - The tooltips (mitcad#3603, GitHub mitcad/Mitcad#1212), in both
#     parts: on a face, Isolate "Shows only the selected bodies" and
#     Isolate Component "Shows the picked component placement, including
#     its visible bodies and nested components"; the root's body's Isolate
#     the same as a face's.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-isolate-component-menu-test.sh

source "$(dirname "$0")/ui-test-lib.sh"

ROOT=$(cd "$(dirname "$0")/.." && pwd)
CLI=${UI_CLI:-$(dirname "$UI_APP")/../tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "${TMPDIR:-$ROOT/build}/ui-isolate-component-menu.XXXXXX") || exit 2
FILE=$WORK/design.mitcad
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT

R='r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}'
# Part (C1, Part:1 = O1): Sketch1 (F1) 30 x 20, Extrude1 (F2) 10 up:
# F2.b0; Sketch2 (F3) 20 x 20 at x = 40, Extrude2 (F4) 10 up: F4.b0.
# Pin (C2, Pin:1 = O1/O2) in Part: Sketch3 (F5) 10 x 10 at x = 80,
# Extrude3 (F6) 10 up: F6.b0. Part:2 (O3) 60 mm along Y. The root:
# Sketch4 (F7) 30 x 20 at y = -50, Extrude4 (F8) 10 up: F8.b0.
cat > "$WORK/model.json" << EOF
[
  {"cmd": "create_component", "name": "Part"},
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 30, "height": 20},
  {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": "$R"}],
    "extent": {"type": "distance", "distance": 10}, "operation": "new_body"}},
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_rectangle", "sketch": "F3", "corner": [40, 0], "width": 20, "height": 20},
  {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F3", "region": "$R"}],
    "extent": {"type": "distance", "distance": 10}, "operation": "new_body"}},
  {"cmd": "create_component", "name": "Pin"},
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_rectangle", "sketch": "F5", "corner": [80, 0], "width": 10, "height": 10},
  {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F5", "region": "$R"}],
    "extent": {"type": "distance", "distance": 10}, "operation": "new_body"}},
  {"cmd": "activate_component", "component": "Root"},
  {"cmd": "copy_occurrence", "occurrence": "Part:1", "transform": {"translation": [0, 60, 0]}},
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_rectangle", "sketch": "F7", "corner": [0, -50], "width": 30, "height": 20},
  {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F7", "region": "$R"}],
    "extent": {"type": "distance", "distance": 10}, "operation": "new_body"}}
]
EOF
"$CLI" run "$WORK/model.json" --save "$FILE" > "$WORK/cli.log" 2>&1 || { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; }

TIP_BODIES="Shows only the selected bodies"
TIP_COMPONENT="Shows the picked component placement, including its visible bodies and nested components"

ALL="F2.b0 in O1, F2.b0 in O3, F4.b0 in O1, F4.b0 in O3, F6.b0 in O1/O2, F6.b0 in O3/O2, F8.b0"

# sorted "a, b, c": the list's entries in sorted order, ", " between them.
sorted() {
  sed 's/, /\n/g' <<< "$1" | LC_ALL=C sort | paste -sd '|' | sed 's/|/, /g'
}

# expect_shown "bodies" description: the view's last "Bodies shown" line
# lists exactly those bodies (in any order).
expect_shown() {
  local line i want
  want=$(sorted "$1")
  for i in $(seq 1 60); do
    ui_sync
    line=$(grep "^Bodies shown: " "$UI_LOG" | tail -1)
    [ "$(sorted "${line#Bodies shown: }")" = "$want" ] && { echo "ok   $2 ($line)"; return; }
    ui_poll_pause "$i"
  done
  ui_fail "$2: '$line', not the bodies $want"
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

# expect_tip "entry" "tip" description: the entry of the context menu just
# opened, made the active one with the arrow keys as ui_menu_choose does,
# logs its tooltip; the menu closed again with Escape.
expect_tip() {
  local index
  ui_expect_new "Context menu: " "the context menu opened"
  index=$(menu_entries | grep -nxF "$1" | head -1 | cut -d: -f1)
  [ -n "$index" ] || ui_fail "$3: '$1' is not in the menu: $(menu_entries | paste -sd '|')"
  index=$((index - $(ui_menu_skipped $((index - 1)))))
  ui_sync
  ui_mark
  xdotool key --delay 80 --repeat "$index" Down
  ui_expect_new "Context menu tip $1: $2" "$3"
  ui_step "Escape (close the menu)"        ui_key Escape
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
# in the top right corner and has a menu of its own), taken in the room
# the cards over the view leave free, where the fit put the model
# (mitcad#5991).
empty_space_menu() {
  ui_step "Escape (clear the selection)"   ui_key Escape
  ui_mark
  UI_VIEW_FREE=1 ui_step "right-click empty space" ui_view_click 8 10 3
  expect_menu "Command Search" yes "the view's context menu, not the orientation cube's"
  expect_menu "Set Orbit Center Here" no "the right-click is over empty space"
}

# unisolate_from_empty_space: Unisolate over empty space.
unisolate_from_empty_space() {
  empty_space_menu
  expect_menu "Unisolate" yes "over empty space: Unisolate"
  ui_mark
  ui_step "Unisolate"                      ui_menu_choose "Unisolate"
  ui_expect_new "Unisolated" "unisolated"
}

echo "=== Isolate and Isolate Component in the default layout"
ui_start_display
ui_start_app --open "$FILE"
ui_step "fit (F6)"                         ui_key F6
expect_shown "$ALL" "everything shown"

echo "--- The tooltips of Isolate and Isolate Component on a face"
ui_mark
ui_step "right-click body Part in Part:1"  ui_click_logged "Body F2.b0 in O1" 3
expect_tip "Isolate" "$TIP_BODIES" "Isolate's tooltip: the selected bodies"
ui_mark
ui_step "right-click body Part in Part:1"  ui_click_logged "Body F2.b0 in O1" 3
expect_tip "Isolate Component" "$TIP_COMPONENT" "Isolate Component's tooltip: the picked placement"
ui_step "Escape (clear the selection)"     ui_key Escape

echo "--- A face of Part's body in Part:1: Isolate, then Isolate Component"
ui_mark
ui_step "right-click body Part in Part:1"  ui_click_logged "Body F2.b0 in O1" 3
expect_menu "Isolate" yes "the menu offers Isolate"
expect_menu "Isolate Component" yes "and Isolate Component"
expect_menu "Unisolate" no "and no Unisolate: nothing is isolated"
ui_mark
ui_step "Isolate"                          ui_menu_choose "Isolate"
isolated_line "Isolated body F2.b0 in O1"
expect_shown "F2.b0 in O1" "Isolate: the one body picked, in Part:1"
ui_mark
ui_step "right-click body Part in Part:1"  ui_click_logged "Body F2.b0 in O1" 3
expect_menu "Isolate Component" yes "isolated, Isolate Component still offered"
expect_menu "Unisolate" yes "with Unisolate"
ui_mark
ui_step "Isolate Component"                ui_menu_choose "Isolate Component"
isolated_line "Isolated component C1 in O1"
expect_shown "F2.b0 in O1, F4.b0 in O1, F6.b0 in O1/O2" \
  "Part:1 with both its bodies and Pin's; Part:2 and the root's body left out"
unisolate_from_empty_space
expect_shown "$ALL" "everything shown again"

echo "--- Pin's body in Part:1: Pin:1 in Part:1 alone"
ui_step "Escape (close the menu)"          ui_key Escape
ui_mark
ui_step "right-click Pin's body in Part:1" ui_click_logged "Body F6.b0 in O1/O2" 3
expect_menu "Isolate Component" yes "the nested occurrence offers Isolate Component"
ui_mark
ui_step "Isolate Component"                ui_menu_choose "Isolate Component"
isolated_line "Isolated component C2 in O1/O2"
expect_shown "F6.b0 in O1/O2" "Pin in Part:1 alone, not the Pin in Part:2"
unisolate_from_empty_space
expect_shown "$ALL" "everything shown again"

echo "--- The root's body and an ambiguous pick: no Isolate Component"
ui_step "Escape (close the menu)"          ui_key Escape
ui_mark
ui_step "right-click the root's body"      ui_click_logged "Body F8.b0" 3
expect_menu "Isolate" yes "the root's body offers Isolate"
expect_menu "Isolate Component" no "and no Isolate Component"
ui_step "Escape (close the menu)"          ui_key Escape
ui_mark
ui_step "right-click the root's body"      ui_click_logged "Body F8.b0" 3
expect_tip "Isolate" "$TIP_BODIES" "the root's body: Isolate's tooltip the selected bodies"
ui_step "Escape (clear the selection)"     ui_key Escape
ui_mark
ui_step "click body Part in Part:1"        ui_click_logged "Body F2.b0 in O1"
ui_step "Ctrl+click body Part in Part:2"   xdotool mousemove $(ui_logged_at "Body F2.b0 in O3") keydown ctrl click 1 keyup ctrl
ui_step "right-click body Part in Part:2"  ui_click_logged "Body F2.b0 in O3" 3
ui_expect_new "Hide 2 Components" "both faces kept selected"
expect_menu "Isolate" yes "two occurrences: Isolate offered"
expect_menu "Isolate Component" no "but no Isolate Component"
ui_step "Escape (close the menu)"          ui_key Escape

echo "--- A body hidden by its light bulb stays hidden"
ui_step "Escape (clear the selection)"     ui_key Escape
ui_mark
ui_step "right-click Body1 in Part:1"      ui_click_logged "Body F4.b0 in O1" 3
ui_step "Hide > Hide Body"                 ui_menu_choose "Hide" "Hide Body"
ui_expect_new "Hid body " "Body1's light bulb off"
expect_shown "F2.b0 in O1, F2.b0 in O3, F6.b0 in O1/O2, F6.b0 in O3/O2, F8.b0" "Body1 hidden in both"
ui_step "Escape (clear the selection)"     ui_key Escape
ui_mark
ui_step "right-click body Part in Part:1"  ui_click_logged "Body F2.b0 in O1" 3
ui_mark
ui_step "Isolate Component"                ui_menu_choose "Isolate Component"
isolated_line "Isolated component C1 in O1"
expect_shown "F2.b0 in O1, F6.b0 in O1/O2" "Part:1's shown bodies, Body1 still hidden"
unisolate_from_empty_space
expect_shown "F2.b0 in O1, F2.b0 in O3, F6.b0 in O1/O2, F6.b0 in O3/O2, F8.b0" \
  "the rest shown again, Body1 still hidden"
ui_stop_app

echo "=== Floating"
ui_start_app --open "$FILE" --chrome=floating
ui_step "fit (F6)"                         ui_key F6
expect_shown "$ALL" "Floating: everything shown (the design as saved)"
ui_mark
ui_step "right-click body Part in Part:1"  ui_click_logged "Body F2.b0 in O1" 3
expect_tip "Isolate" "$TIP_BODIES" "Floating: Isolate's tooltip"
ui_mark
ui_step "right-click body Part in Part:1"  ui_click_logged "Body F2.b0 in O1" 3
expect_tip "Isolate Component" "$TIP_COMPONENT" "Floating: Isolate Component's tooltip"
ui_mark
ui_step "right-click body Part in Part:1"  ui_click_logged "Body F2.b0 in O1" 3
expect_menu "Isolate Component" yes "Floating: Isolate Component offered"
ui_mark
ui_step "Isolate Component"                ui_menu_choose "Isolate Component"
isolated_line "Isolated component C1 in O1"
expect_shown "F2.b0 in O1, F4.b0 in O1, F6.b0 in O1/O2" "Floating: Part:1 alone"
ui_mark
ui_step "right-click body Part in Part:1"  ui_click_logged "Body F2.b0 in O1" 3
expect_menu "Unisolate" yes "Floating: Unisolate offered"
ui_mark
ui_step "Unisolate"                        ui_menu_choose "Unisolate"
ui_expect_new "Unisolated" "Floating: unisolated"
expect_shown "$ALL" "Floating: everything shown again"

grep -q "Recompute failed" "$UI_LOG" && ui_fail "a recompute failed"
ui_finish "UI isolate component menu"
