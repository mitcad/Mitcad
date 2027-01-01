#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# The Notebook's look (mitcad#8137): a one-off visual check, not a recurring
# test (its name is not ui-*-test.sh, so no check picks it up). A design made
# with mitcad-cli: a 60 x 40 plate as high as the parameter `width`, the
# component Arm beside it, a page with a heading, links, a value, a table, code
# and to-dos of each state, the page pinned to the plate, a Named Place, to-dos
# with pins, and a drawing with a section of the page on its sheet. Pictures of
# the screen, for <layout>-<theme> docked and floating, light and dark, and
# narrow (Docked, light, 150 % text size, a window 900 x 700):
#   <dir>/<name>-page.png     the page in its panel, the pins in the view
#   <dir>/<name>-writing.png  the cursor in a line with a link: its signs shown
#   <dir>/<name>-entry.png    Add To-do's quick entry at the plate's top face
#   <dir>/<name>-todos.png    Open To-dos
#   <dir>/<name>-sheet.png    the page's section on the sheet
# and the app's log as <dir>/<name>.log.
#
# What to look for (docs/ui-conventions.md): the page reads as formatted text
# with no signs but in the cursor's line; a to-do's three states told apart
# without their colours; the pins of to-dos (round, with a number), of pages
# and of Named Places not mistaken for each other or for the annotations;
# nothing cut or covered in the narrow window with larger text; the sheet's
# page as the drawing's other texts.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-notebook-look.sh <dir>

source "$(dirname "$0")/ui-test-lib.sh"

DIR=${1:?usage: tools/ui-notebook-look.sh <dir>}
mkdir -p "$DIR" "$XDG_CONFIG_HOME/Mitcad"
DIR=$(cd "$DIR" && pwd)
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
trap 'ui_cleanup' EXIT
R='r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}'
TOP="F2:end($R)"

cat > "$DIR/design.json" << JSON
[
  {"cmd": "add_parameter", "name": "width", "value": "20 mm"},
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 60, "height": 40},
  {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": "$R"}],
    "extent": {"type": "distance", "distance": "width"}, "operation": "new_body"}},
  {"cmd": "create_component", "name": "Arm"},
  {"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [80, 0], "length": 20, "width": 20,
    "height": 30, "operation": "new_body"}},
  {"cmd": "activate_component", "component": "C0"},
  {"cmd": "add_named_place", "name": "Bearing seat", "target": {"body": "F2.b0", "face": "F2:side(c1[c4,c2])"}},
  {"cmd": "add_page", "name": "Load test", "text": "# Load test\nThe plate [[Extrude1]] bent at **40 N**; it is ![[width]] high. The [[Bearing seat]] stayed flat.\n\n## Results\n| Load | Bend |\n| --- | --- |\n| 20 N | 0.3 mm |\n| 40 N | 1.4 mm |\n\n> Weighed dry, at 21 °C.\n\n- [ ] Make the plate thicker\n- [?] Round the edges of [[Arm]]\n- [x] Measure again after a day\n\n\`\`\`\nbend = load / stiffness\n\`\`\`"},
  {"cmd": "add_page", "name": "Delivery", "folder": "Notes", "text": "In one box, with the screws."},
  {"cmd": "pin_page", "id": "N1", "target": {"item": {"body": "F2.b0", "face": "$TOP"}}},
  {"cmd": "add_comment", "text": "add a hole here", "target": {"body": "F2.b0", "face": "F2:side(c2[c1,c3])"}},
  {"cmd": "add_component_todo", "component": "C1", "text": "make it in one piece"},
  {"cmd": "add_drawing", "size": "A3", "template": "iso"},
  {"cmd": "add_drawing_annotation", "drawing": "D1", "sheet": 0, "type": "notebook_page", "at": [30, 260],
   "notebook_page": {"page": "N1", "section": "Results", "size": [140, 90]}}
]
JSON
"$CLI" run "$DIR/design.json" --save "$DIR/design.mitcad" > "$DIR/cli.log" 2>&1 ||
  { cat "$DIR/cli.log"; ui_fail "mitcad-cli"; }

# shot name: the screen once the view has settled, the mouse away.
shot() {
  xdotool mousemove 5000 5000
  ui_wait_idle
  ui_sync
  sleep 2
  ui_capture "$DIR/$1.png"
  echo "ok   $DIR/$1.png"
}

# in_sight row folder: the Browser's row, its folder opened when it is folded.
in_sight() {
  ui_place_valid "Browser Root/$1" && return
  ui_mark
  ui_step "open the folder $2"           ui_click_logged "Browser arrow Root/$2"
  ui_expect_new "Browser Root/$1 at " "the row in sight"
}

# pictures name layout theme text-size [width height]
pictures() {
  echo "--- $1"
  printf '[appearance]\ntheme=%s\ntextSize=%s\n' "$3" "$4" > "$XDG_CONFIG_HOME/Mitcad/Mitcad.conf"
  ui_start_app --ui=qt --no-mcp --chrome="$2" --open "$DIR/design.mitcad"
  [ -z "${5:-}" ] || ui_step "the window $5 x $6" xdotool windowsize "$UI_WINDOW" "$5" "$6"
  ui_step "fit (F6)"                     ui_key F6
  ui_expect_log "Notebook pins drawn: " "the pins"
  ui_mark
  ui_step "Add To-do (search)"           ui_command "Add To-do"
  ui_expect_new "To-do field waits for a pick" "it asks for a pick"
  ui_step "pick the plate's top face"    ui_click_pick "face F2.b0/F2:end("
  ui_expect_new "To-do field at " "the line at the face"
  ui_step "a to-do"                      xdotool type --delay 40 -- "add a hole here"
  shot "$1-entry"
  ui_mark
  ui_step "end it (Esc)"                 ui_key Escape
  ui_expect_new "Quick to-do finished" "ended"
  ui_mark
  ui_step "To-dos (search)"              ui_command "To-dos"
  ui_expect_new "Comments window opened: " "Open To-dos"
  ui_step "its first row"                ui_click_logged "Comments row C1"
  shot "$1-todos"
  ui_focus_dialog '^Open To-dos'
  ui_step "close it (Esc)"               ui_key Escape
  ui_focus_main
  in_sight "Notebook/Load test" Notebook
  ui_mark
  ui_step "open the page (double-click)" ui_double_click_logged "Browser Root/Notebook/Load test"
  ui_expect_new "Page opened: N1" "the page opened"
  ui_expect_new "Page link 1 at" "its links"
  shot "$1-page"
  ui_step "click into its second line"   ui_click_logged "Page line 2"
  shot "$1-writing"
  in_sight "Drawings/Drawing1" Drawings
  ui_mark
  ui_step "open Drawing1 (double-click)" ui_double_click_logged "Browser Root/Drawings/Drawing1"
  ui_expect_new "Drawing opened: D1 Drawing1, sheet 1 of 1" "the drawing opened"
  ui_expect_new "Drawing sheet drawn: " "its sheet drawn"
  shot "$1-sheet"
  cp -f "$UI_LOG" "$DIR/$1.log"
  ui_crashed && ui_fail "the application crashed"
  ui_stop_app
}

ui_start_display
for layout in docked floating; do
  for theme in light dark; do
    pictures "$layout-$theme" "$layout" "$theme" 100
  done
done
pictures narrow docked light 150 900 700
ui_finish "Notebook look pictures in $DIR"
