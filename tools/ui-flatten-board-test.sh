#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/BoardSwitchCommands.cpp app/commands/BoardSwitchCommands.hpp app/commands/ModifyCommands.cpp
# check-all sources: app/browser/BrowserPanel.cpp app/browser/BrowserPanel.hpp app/browser/BrowserBoard.hpp
# check-all sources: app/browser/BrowserController.cpp app/browser/DocumentSnapshot.cpp app/browser/DocumentSnapshot.hpp
# check-all sources: app/MainWindowContextMenu.cpp app/resources/layout/default.json
# check-all sources: core/model/src/features/flatten_board.rs core/model/src/features/bend_again.rs
# check-all sources: core/model/src/document/board_switch.rs core/model-api/src/board_switch.rs tools/cli
# A bent board switched between its flat and its bent shape through the real
# UI, on designs mitcad-cli makes.
#
# Floating: a board 400 x 100 x 18 mm (Box1, F1, Body1) with a V-fold bent
# by Bend Board (BendBoard1, F3, as tools/ui-bend-board-test.sh). Its row
# shows Bent; the row's menu has Flatten Board, which adds FlattenBoard1,
# and the row shows Flat; the menu then has Bend Again, which takes
# FlattenBoard1 away. A face of the board right-clicked in the view offers
# the switch in its Solid submenu. Flatten Board from the Modify group with
# nothing selected; FlattenBoard1 double-clicked in the timeline has no edit
# panel; a hole in the flat board; a click on the row's Flat adds BendAgain1,
# and one Undo takes it back.
#
# Docked: two such boards and Body3, 700 x 100 x 18 mm with a row of five
# 2 mm saw kerfs that bends it 37.5° on a 200 mm radius. Nothing selected:
# neither command can be chosen. A block joined across Body1's bend: the switch is refused with the
# model's words and nothing is added. A cut wholly in the wood Body2's bend
# stretches: the switch is added with its warning. Two boards selected: the
# row's menu cannot switch. Body3 switched by its badge: flat (all five kerfs
# open, saved with the flat board's volume) and bent again, nothing left of it
# in the timeline.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-flatten-board-test.sh [folder for screenshots]

source "$(dirname "$0")/ui-test-lib.sh"

SHOTS=${1:-}
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
WORK=$(mktemp -d /tmp/mitcad-ui-flatten-board.XXXXXX)
FILE=$WORK/model.mitcad
BOARDS=$WORK/boards.mitcad
trap 'ui_cleanup; rm -rf "$WORK"' EXIT

shot() {
  if [ -n "$SHOTS" ]; then
    ui_wait_idle
    ui_capture "$SHOTS/$1.png"
  fi
}

# board F Y: a V-fold's board (the features F, F + 1 and F + 2), its long
# side at Y.
board() {
  cat << EOS
  {"cmd": "add_feature", "def": {"type": "box", "plane": {"type": "origin", "plane": "xy"},
    "corner": [0, $2], "length": 400, "width": 100, "height": 18, "operation": "new_body"}},
  {"cmd": "add_feature", "def": {"type": "kerf_cuts", "body": "F$1.b0", "face": "F$1:top",
    "from_face": "F$1:side3", "measure_to": "middle", "distance": 200, "radius": 18,
    "angle": "90 deg", "tool": "tapered_flat", "diameter": 40, "included_angle": "90 deg",
    "min_thickness": 2}},
  {"cmd": "add_feature", "def": {"type": "bend_board", "bends": [{"kerf_cuts": "F$(($1 + 1))", "amount": 100}]}}
EOS
}
# sawn_board F Y: the board of the saw kerfs, the same three features: each
# kerf 15 deep closes by 2 atan(1 / 15) = 7.6°, five make 37.5°.
sawn_board() {
  cat << EOS
  {"cmd": "add_feature", "def": {"type": "box", "plane": {"type": "origin", "plane": "xy"},
    "corner": [0, $2], "length": 700, "width": 100, "height": 18, "operation": "new_body"}},
  {"cmd": "add_feature", "def": {"type": "kerf_cuts", "body": "F$1.b0", "face": "F$1:top",
    "from_face": "F$1:side3", "measure_to": "middle", "distance": 350, "radius": 200,
    "angle": "37.5 deg", "kerf_width": 2, "min_thickness": 3}},
  {"cmd": "add_feature", "def": {"type": "bend_board", "bends": [{"kerf_cuts": "F$(($1 + 1))", "amount": 100}]}}
EOS
}
{ echo "["; board 1 0; echo "]"; } > "$WORK/model.json"
{
  echo "["
  board 1 0
  echo ","
  board 4 200
  echo ","
  sawn_board 7 400
  cat << 'EOS'
  ,
  {"cmd": "add_feature", "def": {"type": "box",
    "plane": {"origin": [0, 0, 18], "normal": [0, 0, 1], "x_axis": [1, 0, 0]}, "corner": [164, 0],
    "length": 20, "width": 100, "height": 20, "operation": "join", "participants": ["F1.b0"]}},
  {"cmd": "add_feature", "def": {"type": "box",
    "plane": {"origin": [0, 200, -1], "normal": [0, 0, 1], "x_axis": [1, 0, 0]}, "corner": [200.5, -1],
    "length": 3, "width": 102, "height": 2, "operation": "cut", "participants": ["F4.b0"]}}
]
EOS
} > "$WORK/boards.json"
"$CLI" run "$WORK/model.json" --save "$FILE" > "$WORK/cli.log" 2>&1 ||
  { cat "$WORK/cli.log"; ui_fail "mitcad-cli model"; }
"$CLI" run "$WORK/boards.json" --save "$BOARDS" > "$WORK/cli.log" 2>&1 ||
  { cat "$WORK/cli.log"; ui_fail "mitcad-cli boards"; }

ROW="Root/Bodies/Body1"

# menu_has "entry" yes|no what: whether the menu opened last has an entry.
menu_has() {
  local entries
  entries=" | $(grep -F "Context menu: " "$UI_LOG" | tail -1 | sed 's/.*Context menu: //') | "
  case "$2:$entries" in
    yes:*" | $1 | "* | no:*) ;;
    *) ui_fail "$3: $1 is not in $entries" ;;
  esac
  if [ "$2" = no ] && [[ $entries == *" | $1 | "* ]]; then
    ui_fail "$3: $1 is in $entries"
  fi
  echo "ok   $3"
}

# row_menu ROW: the menu of a body's row.
row_menu() {
  ui_mark
  ui_step "right-click $1's row"           ui_click_logged "Browser $1" 3
  ui_expect_new "Context menu: " "the row's menu opened"
}

ui_start_display
# Not in the Docked twin, whose pass uses nothing these steps leave (mitcad#7779).
if ui_layout_pass floating; then
  ui_start_app --chrome=floating --open "$FILE"
  ui_step "fit (F6)"                         ui_key F6
  ui_expect_log "Bodies shown: F1.b0" "the board shown"
  ui_expect_log "Browser board $ROW: Bent" "the row shows Bent"
  ui_expect_log "Browser board badge $ROW at " "in its place"
  shot row-bent

  echo "--- The row's menu flattens the board"
  row_menu "$ROW"
  menu_has "Flatten Board" yes "the menu has Flatten Board"
  menu_has "Bend Again" no "and no Bend Again"
  shot menu-bent
  ui_mark
  ui_step "Flatten Board"                    ui_menu_choose "Flatten Board"
  ui_expect_new "Board Body1: flat (added FlattenBoard1)" "FlattenBoard1 added" 30
  ui_expect_new "Browser board $ROW: Flat" "the row shows Flat"
  ui_expect_new "Timeline FlattenBoard1 at" "FlattenBoard1 in the timeline"
  shot row-flat

  echo "--- And bends it again: nothing happened to it, FlattenBoard1 goes"
  row_menu "$ROW"
  menu_has "Bend Again" yes "the menu has Bend Again"
  menu_has "Flatten Board" no "and no Flatten Board"
  shot menu-flat
  ui_mark
  ui_step "Bend Again"                       ui_menu_choose "Bend Again"
  ui_expect_new "Board Body1: bent (removed FlattenBoard1)" "FlattenBoard1 removed" 30
  ui_expect_new "Browser board $ROW: Bent" "the row shows Bent"

  echo "--- The view's menu on a face of the board"
  ui_step "nothing selected (Esc)"           ui_key Escape
  ui_mark
  ui_step "right-click the board"            ui_view_click 50 60 3
  ui_expect_new "Context menu: " "the view's menu opened"
  grep -F "Context menu Solid: " "$UI_LOG" | tail -1 | grep -qF "Flatten Board" ||
    ui_fail "the view's Solid submenu has no Flatten Board"
  grep -F "Context menu Solid: " "$UI_LOG" | tail -1 | grep -qF "Bend Again" &&
    ui_fail "the view's Solid submenu has Bend Again on a bent board"
  echo "ok   the Solid submenu has Flatten Board alone"
  ui_mark
  ui_step "Solid > Flatten Board"            ui_menu_choose "Solid" "Flatten Board"
  ui_expect_new "Board Body1: flat (added FlattenBoard1)" "FlattenBoard1 added from the view" 30
  ui_mark
  ui_step "Undo (Ctrl+Z)"                    ui_key ctrl+z
  ui_expect_new "Browser board $ROW: Bent" "one Undo takes it back" 30

  echo "--- Flatten Board from the Modify group, nothing selected"
  ui_step "nothing selected (Esc)"           ui_key Escape
  ui_wait_idle
  ui_mark
  ui_step "Modify > Flatten Board"           ui_ribbon_menu_choose "Flatten Board" SOLID/MODIFY
  ui_expect_new "Board Body1: flat (added FlattenBoard1)" "the design's only bent board" 30
  ui_expect_new "Browser board $ROW: Flat" "the row shows Flat"
  ui_double_click_expect "Timeline FlattenBoard1" " (flatten_board): no edit panel" "the step has no panel"
  ui_expect_new "Message band: info This feature has no edit panel yet." "said in words"
  grep -q "Edit Parameters offered\|yet\. Its values can be changed" < <(tail -n +$((UI_MARK + 1)) "$UI_LOG") &&
    ui_fail "the notice names values the step does not have"
  echo "ok   and without values the step does not have"
  # Its uid: those of the steps taken away are not given again.
  FLATTEN=$(sed -n 's/^Edit of \(F[0-9]*\) (flatten_board): no edit panel.*/\1/p' "$UI_LOG" | tail -1)

  echo "--- A hole in the flat board, then a click on Flat"
  ui_step "nothing selected (Esc)"           ui_key Escape
  ui_mark
  ui_step "hole (H)"                         ui_key h
  ui_expect_new "Command Hole started" "hole started"
  ui_expect_new "Pick places:" "the picks are logged"
  ui_step "click the board's top"            ui_click_pick "face F1.b0/F1:top"
  ui_expect_new "Hole Place On: 1 face" "the face picked"
  ui_expect_new "Preview Hole: ok" "previewed" 30
  ui_mark
  ui_step "OK (Enter)"                       ui_key Return
  ui_expect_new "Added Hole as F" "the hole added" 30
  HOLE=$(sed -n 's/^Added Hole as \(F[0-9]*\)$/\1/p' "$UI_LOG" | tail -1)
  ui_wait_idle
  ui_mark
  ui_step "click Flat"                       ui_click_logged "Browser board badge $ROW"
  ui_expect_new "Board Body1: bent (added BendAgain1)" "BendAgain1 added" 30
  ui_expect_new "Browser board $ROW: Bent" "the row shows Bent"
  ui_expect_new "Timeline BendAgain1 at" "BendAgain1 in the timeline"
  ui_mark
  ui_step "Undo (Ctrl+Z)"                    ui_key ctrl+z
  ui_expect_new "Browser board $ROW: Flat" "one Undo makes it flat again" 30
  ui_mark
  ui_key ctrl+s
  ui_expect_new "Saved $FILE" "saved"
  cat > "$WORK/check.json" << EOS
[
  {"expect": {"feature": "$FLATTEN", "status": "ok"}},
  {"expect": {"feature": "$HOLE", "status": "ok"}},
  {"expect": {"query": {"query": "board_states"},
    "result": [{"body": "F1.b0", "shape": "flat", "last_switch": "$FLATTEN"}]}}
]
EOS
  "$CLI" run "$WORK/check.json" --open "$FILE" > "$WORK/check.log" 2>&1 ||
    { cat "$WORK/check.log"; ui_fail "the saved board is not flat by FlattenBoard1"; }
  echo "ok   saved flat, BendAgain1 taken back"
  grep -q "Recompute failed" "$UI_LOG" && ui_fail "a recompute failed"
  ui_stop_app
fi

echo "=== Docked: three boards"
if ui_layout_part docked; then
  ui_start_app --chrome=docked --open "$BOARDS"
  ui_expect_log "Browser board Root/Bodies/Body1: Bent" "Body1 bent"
  ui_expect_log "Browser board Root/Bodies/Body3: Bent" "and Body3"
  ui_mark
  ui_step "open the Modify menu"             ui_click_logged "Ribbon SOLID/MODIFY"
  ui_expect_new "Ribbon menu SOLID/MODIFY: " "the Modify menu opened"
  ui_step "close it (Esc)"                   ui_key Escape
  for entry in "Flatten Board" "Bend Again"; do
    grep "^Ribbon menu disabled SOLID/MODIFY: " "$UI_LOG" | tail -1 | grep -qF "$entry" ||
      ui_fail "$entry can be chosen with three boards and none selected"
  done
  echo "ok   neither can be chosen: three boards, none selected"

  echo "--- Wood joined across the bend: refused, nothing added"
  ui_mark
  ui_step "click Body1's Bent"               ui_click_logged "Browser board badge Root/Bodies/Body1"
  ui_expect_new "Message band: error Box4 joins wood across the bend of KerfCuts1: join it to one side of the bend" \
    "the switch refused in the model's words" 30
  ui_wait_idle
  grep -q "Browser board Root/Bodies/Body1: Flat" "$UI_LOG" && ui_fail "the refused board shows Flat"
  grep -q "Timeline FlattenBoard1 at" "$UI_LOG" && ui_fail "the refused switch left a step"
  echo "ok   Body1 stays bent, no step added"
  shot refused

  echo "--- A cut only in the stretched wood: a warning, the board flat"
  ui_mark
  ui_step "click Body2's Bent"               ui_click_logged "Browser board badge Root/Bodies/Body2"
  ui_expect_new "Board Body2: flat (added FlattenBoard1)" "Body2 flattened" 30
  ui_expect_new "Feature warnings: FlattenBoard1: " "its warning on the timeline and in the badge"
  ui_expect_new "Message band: warning Flatten Board on Body2: Box5 cuts only the wood stretched by the bend of KerfCuts2: there is nothing of it on the flat board" \
    "and said as a message"
  shot warning

  echo "--- Two boards selected: the menu cannot switch"
  ui_step "click Body2"                      ui_click_logged "Browser Root/Bodies/Body2"
  ui_step "Ctrl+click Body3"                 xdotool mousemove $(ui_logged_at "Browser Root/Bodies/Body3") keydown ctrl click 1 keyup ctrl
  ui_wait_idle
  row_menu "Root/Bodies/Body3"
  ui_expect_new "Context menu disabled: Flatten Board" "Flatten Board cannot be chosen"
  ui_step "close it (Esc)"                   ui_key Escape

  echo "--- The row of saw kerfs, 37.5°, by its badge there and back"
  ui_step "nothing selected (Esc)"           ui_key Escape
  ui_wait_idle
  ui_mark
  ui_step "click Body3's Bent"               ui_click_logged "Browser board badge Root/Bodies/Body3"
  ui_expect_new "Board Body3: flat (added FlattenBoard2)" "Body3 flattened" 30
  ui_expect_new "Browser board Root/Bodies/Body3: Flat" "the row shows Flat"
  shot saw-kerfs-flat
  ui_mark
  ui_key ctrl+s
  ui_expect_new "Saved $BOARDS" "saved"
  # 700 x 100 x 18 less five kerfs, 2 x 15 x 100 each.
  cat > "$WORK/check.json" << 'EOS'
[
  {"expect": {"query": {"query": "kerf_cuts", "uid": "F8"}, "result": {"count": 5, "angle_deg": 37.5}, "tolerance": 1e-06}},
  {"expect": {"body": "F7.b0", "volume": 1245000}},
  {"expect": {"body": "F7.b0", "bbox": {"min": [0, 400, 0], "max": [700, 500, 18]}, "tolerance": 1e-06}}
]
EOS
  "$CLI" run "$WORK/check.json" --open "$BOARDS" > "$WORK/check.log" 2>&1 ||
    { cat "$WORK/check.log"; ui_fail "the saved Body3 is not the flat board"; }
  echo "ok   Body3 saved flat"
  ui_mark
  ui_step "click Body3's Flat"               ui_click_logged "Browser board badge Root/Bodies/Body3"
  ui_expect_new "Board Body3: bent (removed FlattenBoard2)" "bent again, the step gone" 30
  ui_expect_new "Browser board Root/Bodies/Body3: Bent" "the row shows Bent"
  shot saw-kerfs-bent
  grep -q "Recompute failed" "$UI_LOG" && ui_fail "a recompute failed"
fi

ui_finish "UI flatten board test"
