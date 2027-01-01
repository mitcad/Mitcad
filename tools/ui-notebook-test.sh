#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/notebook app/browser/BrowserNotebook.cpp app/browser/BrowserController.cpp app/browser/BrowserPanel.cpp
# check-all sources: app/MainWindowComments.cpp app/view/QuickTodo.cpp app/view/CommentPinOverlay.cpp
# check-all sources: core/model/src/notebook.rs core/model/src/notebook core/model/src/document/notebook.rs
# check-all sources: core/model/src/document/comments.rs core/model-api/src/notebook.rs core/model-api/src/comments.rs tools/cli
# The Notebook (mitcad#8137) through the real UI, on a design mitcad-cli
# makes: Extrude1 (F2.b0), a 30 x 20 block on XY as high as the parameter
# `width` (20 mm), and the component Arm beside it.
#   - New Page in the Browser: the page opens beside the view, its row takes
#     its name.
#   - Written: a heading, a line with a link by a click on the block's top
#     face in the view, a value by ![[…]] from the list, and a to-do, which
#     gets its number when its line is left.
#   - A click on the link selects its target.
#   - Pinned from its row's menu; the to-do's box clicked: Done, and the
#     page's pin stays.
#   - The value follows the parameter.
#   - Text typed just before a save is in the file, and the page is there when
#     the design is opened again, in the Floating layout.
#   - Add To-do on the component Arm chosen in the Browser: on the whole
#     component.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-notebook-test.sh [screenshot.png]

source "$(dirname "$0")/ui-test-lib.sh"

SHOT=${1:-}
ROOT=$(cd "$(dirname "$0")/.." && pwd)
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "${TMPDIR:-$ROOT/build}/ui-notebook.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf "$WORK"' EXIT
FILE=$WORK/design.mitcad
R='r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}'

cat > "$WORK/model.json" << JSON
[
  {"cmd": "add_parameter", "name": "width", "value": "20 mm"},
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 30, "height": 20},
  {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": "$R"}],
    "extent": {"type": "distance", "distance": "width"}, "operation": "new_body"}},
  {"cmd": "create_component", "name": "Arm"},
  {"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [45, 0], "length": 10, "width": 10,
    "height": 10, "operation": "new_body"}},
  {"cmd": "activate_component", "component": "C0"}
]
JSON
"$CLI" run "$WORK/model.json" --save "$FILE" > "$WORK/cli.log" 2>&1 || { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; }

type_words() { xdotool type --delay 40 -- "$1"; }

# click_box number: the box of a to-do on the page.
click_box() {
  local at px py
  at=$(grep -F "Page to-do $1 at line " "$UI_LOG" | tail -1 | sed -n 's/.*, box at \([0-9]*\),\([0-9]*\),.*/\1 \2/p')
  [ -n "$at" ] || ui_fail "no box logged for to-do $1"
  read -r px py <<< "$at"
  xdotool mousemove $((X + px * UI_SCALE)) $((Y + py * UI_SCALE)) click 1
}

# offer_over_band: waits until the first offer stands above the message at the
# bottom of the window, which moves the page's card up.
offer_over_band() {
  local offer band
  for _ in $(seq 1 25); do
    offer=$(grep "^Page offer pageOffer1 at " "$UI_LOG" | tail -1 | sed 's/.*,//')
    band=$(grep "^Message band placed: full " "$UI_LOG" | tail -1 | sed 's/^Message band placed: full [0-9]*,\([0-9]*\) .*/\1/')
    [ -n "$offer" ] && [ -n "$band" ] && [ "$offer" -lt "$band" ] && { echo "ok   the offers stand above the message"; return; }
    sleep 0.2
  done
  ui_fail "the message at ${band:-nowhere} covers the offers at ${offer:-nowhere}"
}

# last_pins "text" description: the Notebook's pins as they were drawn last.
last_pins() {
  local last
  last=$(grep "^Notebook pins drawn: " "$UI_LOG" | tail -1)
  [ "$last" = "Notebook pins drawn: $1" ] || ui_fail "$2: $last"
  echo "ok   $2"
}

ui_start_display
ui_start_app --no-mcp --open "$FILE"
ui_step "fit (F6)"                       ui_key F6
ui_expect_log "Bodies shown: F2.b0" "the block shown"

echo "--- A page is made in the Browser and named"
ui_mark
ui_step "right-click the Notebook"       ui_click_logged "Browser Root/Notebook" 3
ui_expect_new "Context menu: New Page | " "its menu"
ui_menu_choose "New Page"
ui_expect_new "Notebook command: add_page" "the page is made"
ui_expect_new "Page opened: N1" "it opens beside the view"
ui_expect_new "Renaming Root/Notebook/Page" "its row takes a name"
ui_step "its name"                       type_words "Test results"
ui_step "(Enter)"                        ui_key Return
ui_expect_new "Renamed Page to Test results" "named"
ui_expect_new "Browser Root/Notebook/Test results at" "its row"

echo "--- It is written: a link by a click in the view, a value from the list, a to-do"
ui_mark
ui_step "click into the page"            ui_click_logged "Page line 1"
ui_step "a heading"                      type_words "# Load test"
ui_step "(Enter)"                        ui_key Return
ui_step "a sentence"                     type_words "Bent at "
ui_expect_new "Pick places:" "where a click in the view gives the page a link"
ui_step "click the block's top face"     ui_click_pick "face F2.b0/F2:end("
ui_expect_new "Page offers: " "what is there is offered"
ui_expect_new "Page offer pageOffer1 at" "as buttons"
ui_expect_new "Message band action Review Content… at" "what was written so far waits for the review"
offer_over_band
ui_step "the feature that made it"       ui_click_logged "Page offer pageOffer1"
ui_expect_new "Page link 1 at" "the link is on the page"
ui_step "to the line's end"              ui_click_logged "Page line 2"
ui_step "(End, Enter)"                   ui_key End Return
ui_step "a value"                        type_words "Its height is ![[wid"
ui_expect_new "Link list: " "the list of the design's items"
ui_step "take the first (Enter)"         ui_key Return
ui_step "(End, Enter)"                   ui_key End Return
ui_expect_new ": found, value 20 mm" "the parameter's value in place"
ui_step "a to-do"                        type_words "- [ ] make it thicker"
ui_step "leave its line (Enter)"         ui_key Return
ui_expect_new "Page to-do 1 at line 4: open, pin none" "the to-do has its number"
ui_expect_new "Comment C1: open, user" "and its record"
ui_step "end the list (Enter)"           ui_key Return

echo "--- The link selects its target"
ui_mark
ui_step "click the link"                 ui_click_logged "Page link 1"
ui_expect_new "Link target shown: feature F2" "Extrude1 is selected and shown"

echo "--- Pinned; the pin stays when the page's to-dos are done"
ui_mark
ui_step "right-click the page's row"     ui_click_logged "Browser Root/Notebook/Test results" 3
ui_expect_new "Context menu: Open | Pin to…" "its menu"
ui_menu_choose "Pin to…"
ui_expect_new "Notebook command: pin_page N1" "pinned to what is selected"
ui_expect_new "Notebook pins drawn: N1 page" "its pin in the view"
[ -z "$SHOT" ] || { ui_capture "$SHOT"; echo "ok   screenshot $SHOT"; }
ui_mark
ui_step "click the to-do's box"          click_box 1
ui_expect_new "Comment C1: resolved" "the to-do is done"
ui_expect_new "Page to-do 1 at line 4: resolved" "its box is ticked"
ui_sync
last_pins "N1 page" "the page's pin stays"

echo "--- The value follows the parameter"
ui_mark
# (The keyboard is in the page until something else is clicked.)
ui_step "click Body1 in the Browser"     ui_click_logged "Browser Root/Bodies/Body1"
ui_step "Edit Parameters (search)"       ui_command "Edit Parameters"
ui_expect_new "Parameters dialog opened" "the parameters"
ui_focus_dialog '^Parameters( |$)'
ui_parameters_tab "User Parameters"
ui_step "edit width's expression"        ui_double_click_logged "Parameters width expression"
ui_sync
ui_key ctrl+a
type_words "25"
ui_key Return
ui_expect_new ": found, value 25 mm" "the page shows the new value"
ui_step "close the window (Escape)"      ui_key Escape
ui_focus_main

echo "--- Typed just before a save"
ui_mark
ui_step "click into the page"            ui_click_logged "Page line 1"
ui_step "(End)"                          ui_key End
ui_step "a word"                         type_words " of Monday"
ui_step "save (Ctrl+S)"                  ui_key ctrl+s
ui_expect_new "Page saved: N1" "the page goes first"
ui_expect_new "Saved " "saved"
grep -qF "# Load test of Monday" "$FILE" || ui_fail "the design file lacks what was typed just before the save"
echo "ok   the file has it"

echo "--- A to-do on a whole component"
ui_mark
ui_step "choose Arm in the Browser"      ui_click_logged "Browser Root/Arm:1"
ui_step "Add To-do (Shift+N)"            ui_key shift+n
ui_expect_new "To-do field at " "the line for it"
ui_step "type the to-do"                 type_words "make it in one piece"
ui_step "add it (Enter)"                 ui_key Return
ui_expect_new '"cmd":"add_component_todo"' "about the component"
ui_expect_new "Comment C2: open, user, Arm: make it in one piece" "by its name"
ui_expect_new "Comment pins drawn: C2 open" "its pin drawn"
ui_step "finish (Esc)"                   ui_key Escape
ui_expect_new "Quick to-do finished" "Esc ends it"
ui_mark
ui_step "save (Ctrl+S)"                  ui_key ctrl+s
ui_expect_new "Saved " "saved"

echo "--- Opened again in the Floating layout"
ui_stop_app
ui_start_app --chrome=floating --no-mcp --open "$FILE"
ui_step "fit (F6)"                       ui_key F6
ui_expect_log "Notebook pins drawn: N1 page" "the page's pin"
# (Below the rows in sight, or in the folded Notebook: a click on the arrow of
# an open one would fold it.)
ui_browser_reveal "Browser Root/Notebook/Test results"
if ! ui_place_valid "Browser Root/Notebook/Test results"; then
  ui_step "open the Notebook's row"      ui_click_logged "Browser arrow Root/Notebook"
fi
ui_mark
ui_step "double-click the page's row"    ui_double_click_logged "Browser Root/Notebook/Test results"
ui_expect_new "Page opened: N1" "the page opens on a card"
ui_expect_new ": found, value 25 mm" "with its value"
ui_expect_new "Page to-do 1 at line 4: resolved" "and its to-do done"
grep -q "Recompute failed" "$UI_LOG" && ui_fail "a recompute failed"
ui_finish "UI Notebook test"
