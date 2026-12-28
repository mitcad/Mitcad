#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/browser/BrowserController.cpp app/MainWindowGroupSeeThrough.cpp app/framework/GroupSeeThrough.cpp app/OcctViewer.cpp
# Set All to Transparent in the Browser's context menus (mitcad#3286, GitHub
# mitcad/Mitcad#901) on a design with a mix of see-through and opaque
# bodies: Block1 in the root has its own Transparent, Block2 has not, Block3
# is hidden; the component Part (Plate, Pin with its own Transparent, Rod,
# and the component Inner with Core nested in it) is placed twice, Part:1
# (O1, Inner:1 at O1/O2) and Part:2 (O3).
#   - The root's row: the whole design see-through; Block3 stays hidden;
#     the menu opened again has the box checked; unchecked, the starting mix
#     again (Block1 and Pin in both placements, nothing else), and no row's
#     Transparent changed.
#   - Part:1's row: its bodies and Inner's Core in that placement alone;
#     Part:2's bodies as they were; unchecked, the starting mix again.
#   - Plate's row in Part:1: Pin and Rod there; Plate itself, Inner's Core
#     and Part:2's bodies (its Rod opaque) as they were; unchecked, the
#     starting mix again.
#   - Pin's own Transparent is still checked on its row after the cycles,
#     Block2's still unchecked.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-group-see-through-test.sh

source "$(dirname "$0")/ui-test-lib.sh"

CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
WORK=$(mktemp -d /tmp/mitcad-ui-group-see-through.XXXXXX)
FILE=$WORK/design.mitcad
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT

R='r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}'
# extrude SKETCH: the sketch's square 10 up as a new body.
extrude() {
  printf '{"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "%s", "region": "%s"}], "extent": {"type": "distance", "distance": 10}, "operation": "new_body"}}' "$1" "$R"
}
# The root: Block1 (F2.b0), Block2 (F4.b0), Block3 (F6.b0, hidden). Part
# (C1, O1) 60 mm beside them: Plate (F8.b0), Pin (F10.b0), Rod (F12.b0);
# Inner (C2, O1/O2) in it: Core (F14.b0). Part:2 (O3) a copy 100 mm along X.
cat > "$WORK/model.json" << EOF
[
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, -40], "width": 20, "height": 20},
  $(extrude F1),
  {"cmd": "rename_body", "uid": "F2.b0", "name": "Block1"},
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_rectangle", "sketch": "F3", "corner": [40, -40], "width": 20, "height": 20},
  $(extrude F3),
  {"cmd": "rename_body", "uid": "F4.b0", "name": "Block2"},
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_rectangle", "sketch": "F5", "corner": [80, -40], "width": 20, "height": 20},
  $(extrude F5),
  {"cmd": "rename_body", "uid": "F6.b0", "name": "Block3"},
  {"cmd": "create_component", "name": "Part", "transform": {"translation": [0, 60, 0]}},
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_rectangle", "sketch": "F7", "corner": [0, 0], "width": 20, "height": 20},
  $(extrude F7),
  {"cmd": "rename_body", "uid": "F8.b0", "name": "Plate"},
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_rectangle", "sketch": "F9", "corner": [30, 0], "width": 10, "height": 10},
  $(extrude F9),
  {"cmd": "rename_body", "uid": "F10.b0", "name": "Pin"},
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_rectangle", "sketch": "F11", "corner": [50, 0], "width": 10, "height": 10},
  $(extrude F11),
  {"cmd": "rename_body", "uid": "F12.b0", "name": "Rod"},
  {"cmd": "create_component", "name": "Inner", "transform": {"translation": [0, 30, 0]}},
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_rectangle", "sketch": "F13", "corner": [0, 0], "width": 10, "height": 10},
  $(extrude F13),
  {"cmd": "rename_body", "uid": "F14.b0", "name": "Core"},
  {"cmd": "activate_component", "component": "Root"},
  {"cmd": "copy_occurrence", "occurrence": "Part:1", "transform": {"translation": [100, 60, 0]}},
  {"cmd": "set_body_transparent", "uid": "F2.b0", "transparent": true},
  {"cmd": "set_body_transparent", "uid": "F10.b0", "transparent": true},
  {"cmd": "set_body_visible", "uid": "F6.b0", "visible": false}
]
EOF
"$CLI" run "$WORK/model.json" --save "$FILE" > "$WORK/cli.log" 2>&1 || { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; }

# The starting mix: Block1, and Pin in both placements.
# (The view logs the count, "View transparent: 3 bodies", and the bodies
# by their keys on a line of their own.)
STARTING="View transparent bodies: F10.b0@O1, F10.b0@O3, F2.b0"

# since_mark "text": whether a line logged after the mark has the text.
since_mark() { tail -n +$((${UI_MARK:-0} + 1)) "$UI_LOG" | grep -qF -- "$1"; }

# expect_none "text" description: no line since the mark has the text.
expect_none() {
  ui_sync
  since_mark "$1" && ui_fail "$2: '$1' logged"
  echo "ok   $2"
}

# last_line "prefix": the last line logged that starts with the prefix.
last_line() { grep -F -- "$1" "$UI_LOG" | tail -1; }

# rows_unchanged: no row's own Transparent changed since the mark (the
# Browser's half-open eye logged "Browser eye <row>: transparent" or
# "...: opaque" as it comes and goes).
rows_unchanged() {
  expect_none ": transparent" "no row became Transparent"
  expect_none ": opaque" "no row's Transparent was turned off"
}

# open_row ROW CHILD: the folded row opened by its arrow; its child (a row
# or an arrow) then has a place.
open_row() {
  ui_mark
  ui_step "open $1"                        ui_click_logged "Browser arrow $1"
  ui_expect_new "$2 at " "$1 opened"
}

# set_all ROW: Set All to Transparent chosen on the row's menu; a placed
# component's has it in In the View (mitcad#7392).
set_all() {
  local submenu=()
  [[ "$1" =~ ^Root/[^/]+:[0-9]+$ ]] && submenu=("In the View")
  ui_step "right-click $1"                 ui_click_logged "Browser $1" 3
  ui_expect_new "Context menu: " "$1's menu"
  ui_step "Set All to Transparent"         ui_menu_choose "${submenu[@]}" "Set All to Transparent"
}

# checked_again ROW: the row's menu opened again has the box checked.
checked_again() {
  ui_mark
  ui_step "right-click $1"                 ui_click_logged "Browser $1" 3
  ui_expect_new "Context menu checked: Set All to Transparent" "checked on $1's menu opened again"
  ui_step "Escape (close the menu)"        ui_key Escape
  ui_step "Escape (clear the selection)"   ui_key Escape
}

# unchecked ROW GROUP: unchecked again; the starting mix, no row's own
# Transparent changed.
unchecked() {
  ui_mark
  set_all "$1"
  ui_expect_new "Set All to Transparent off: $2" "unchecked on $1"
  ui_expect_new "$STARTING" "the starting mix again"
  rows_unchanged
  ui_step "Escape (clear the selection)"   ui_key Escape
}

ui_start_display
ui_start_app --open "$FILE"
ui_step "fit (F6)"                       ui_key F6
ui_expect_log "Browser Root/Part:2 at" "the browser lists Part:2"
ui_expect_log "$STARTING" "Block1 and Pin in both placements see-through, nothing else"
# The Browser opens folded below the root when its rows do not fit
# (BrowserPanel::fitOpenedDesign): then Part:1, its Bodies folder and the
# root's are opened, for the body rows the steps below right-click.
ui_expect_log "Browser opened " "the Browser's rows laid out for the design"
if grep -q "^Browser opened folded" "$UI_LOG"; then
  open_row "Root/Part:1" "Browser arrow Root/Part:1/Bodies"
  open_row "Root/Part:1/Bodies" "Browser Root/Part:1/Bodies/Plate"
  open_row "Root/Bodies" "Browser Root/Bodies/Block2"
fi

echo "--- The root's row: the whole design"
ui_mark
set_all "Root"
ui_expect_new "Set All to Transparent on: design" "checked on the root"
ui_expect_new "View transparent: 10 bodies" "every shown body see-through"
ui_expect_new "View transparent bodies: " "the see-through bodies listed"
last_line "View transparent bodies: " | grep -qF "F6.b0" && ui_fail "hidden Block3 is drawn"
echo "ok   hidden Block3 stays hidden"
rows_unchanged
ui_step "Escape (clear the selection)"   ui_key Escape
checked_again "Root"
unchecked "Root" "design"

echo "--- Part:1's row: its bodies and the nested Core, in that placement alone"
ui_mark
set_all "Root/Part:1"
ui_expect_new "Set All to Transparent on: O1" "checked on Part:1"
ui_expect_new "View transparent bodies: F10.b0@O1, F10.b0@O3, F12.b0@O1, F14.b0@O1/O2, F2.b0, F8.b0@O1" \
  "Part:1's Plate, Rod and Core see-through; Part:2's bodies as they were"
ui_step "Escape (clear the selection)"   ui_key Escape
checked_again "Root/Part:1"
unchecked "Root/Part:1" "O1"

echo "--- Plate's row in Part:1: its siblings there, Plate itself and Part:2 as they were"
ui_mark
set_all "Root/Part:1/Bodies/Plate"
ui_expect_new "Set All to Transparent on: siblings of F8.b0 in O1" "checked on Plate's row"
ui_expect_new "View transparent bodies: F10.b0@O1, F10.b0@O3, F12.b0@O1, F2.b0" \
  "Part:1's Rod see-through; Plate, Core and Part:2's Rod as they were"
ui_step "Escape (clear the selection)"   ui_key Escape
checked_again "Root/Part:1/Bodies/Plate"
unchecked "Root/Part:1/Bodies/Plate" "siblings of F8.b0 in O1"

echo "--- The bodies' own Transparent kept"
ui_mark
ui_step "right-click Pin in Part:1"      ui_click_logged "Browser Root/Part:1/Bodies/Pin" 3
ui_expect_new "Context menu checked: Transparent" "Pin's own Transparent still checked"
ui_step "Escape (close the menu)"        ui_key Escape
ui_step "Escape (clear the selection)"   ui_key Escape
ui_mark
ui_step "right-click Block2"             ui_click_logged "Browser Root/Bodies/Block2" 3
ui_expect_new "Context menu: " "Block2's menu"
# Transparent not among the checked entries; others may be (Selectable,
# checked while the view picks the body, mitcad#3244).
ui_sync
tail -n +$((${UI_MARK:-0} + 1)) "$UI_LOG" | grep -qE 'Context menu checked: (.* [|] )?Transparent( [|]|$)' &&
  ui_fail "Block2's own Transparent still unchecked: Transparent is checked"
echo "ok   Block2's own Transparent still unchecked"
ui_step "Escape (close the menu)"        ui_key Escape
ui_step "Escape (clear the selection)"   ui_key Escape

ui_finish "group see-through"
