#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/files/MainWindowSaveComponent.cpp app/browser core/model/src/document/single_body.rs
# check-all sources: core/model-api/src/single_body.rs tools/cli
# Save as Single Body (mitcad#3421) through the real UI, on a design that
# mitcad-cli makes: a block of the root, and Sub:1 holding a block of its
# own and Pin placed twice, apart from it and from each other:
#   1. Docked: Sub:1's browser row has Save as Single Body… in Save As ▸
#      (W-864; the root's, alone, is in the menu itself); Escape in the
#      file dialog writes nothing; Enter takes the proposed name and writes
#      "Sub Single Body.mitcad" in the design's folder: one base feature,
#      Sub's three solids, no components; the design is not modified.
#   2. Floating: the root's row has it too; a typed path writes the root's
#      four solids.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-save-single-body-test.sh

source "$(dirname "$0")/ui-test-lib.sh"

ROOT=$(cd "$(dirname "$0")/.." && pwd)
CLI=${UI_CLI:-$(dirname "$UI_APP")/../tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "${TMPDIR:-$ROOT/build}/ui-save-single-body.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf "$WORK"' EXIT
FILE=$WORK/bench.mitcad

cat > "$WORK/model.json" << 'EOF'
[
  {"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [0, 0],
    "length": 10, "width": 10, "height": 10, "operation": "new_body"}},
  {"cmd": "create_component", "name": "Sub", "transform": {"translation": [100, 0, 0]}},
  {"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [0, 0],
    "length": 10, "width": 10, "height": 10, "operation": "new_body"}},
  {"cmd": "create_component", "name": "Pin", "transform": {"translation": [20, 0, 0]}},
  {"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [0, 0],
    "length": 5, "width": 5, "height": 5, "operation": "new_body"}},
  {"cmd": "activate_component", "component": "Sub"},
  {"cmd": "copy_occurrence", "occurrence": "Sub:1/Pin:1", "transform": {"translation": [40, 0, 0]}},
  {"cmd": "activate_component", "component": "C0"}
]
EOF
"$CLI" run "$WORK/model.json" --save "$FILE" > "$WORK/cli.log" 2>&1 || { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; }

ENTRY="Save as Single Body…"
# The last "Context menu: ..." line's entries, " | " between them.
menu_line() { grep -F "Context menu: " "$UI_LOG" | tail -1 | sed "s/.*Context menu: //"; }
has() {
  [[ "| $(menu_line | sed 's/…/.../g') |" == *"| ${1//…/...} |"* ]] || ui_fail "'$1' is not in the context menu: $(menu_line)"
  echo "ok   the context menu has $1"
}
# row_menu ROW: the context menu of a browser row ("Browser Root/...").
row_menu() {
  ui_focus_main
  ui_mark
  ui_step "right-click $1"                 ui_click_logged "$1" 3
  ui_expect_new "Context menu: " "the menu of $1 opened"
}
# One base feature and no placed components in a saved design.
single_design() {
  [ -f "$1" ] || ui_fail "$1 was not written"
  [ "$(grep -c '"type": "base"' "$1")" = 1 ] || ui_fail "$1 does not hold one base feature"
  ! grep -q '"type": "box"' "$1" || ui_fail "$1 holds the source's features"
  echo "ok   $(basename "$1") holds one base feature only"
}

echo "--- 1. Docked: Sub:1 as a single body; Escape writes nothing"
ui_start_display
ui_start_app --open "$FILE" --no-native-dialogs
ui_step "fit (F6)"                         ui_key F6
ui_expect_log "Browser Root/Sub:1 at" "the browser lists Sub:1"
row_menu "Browser Root/Sub:1"
ui_expect_new "Context menu Save As: Save Component as Design… | $ENTRY | Save as Fixture…" "Save As has $ENTRY"
ui_mark
ui_step "choose Save as Single Body…"     ui_menu_choose "Save As" "$ENTRY"
ui_expect_new "Save as Single Body of O1: 3 solid(s), 0 left out" "Sub's three solids are taken"
ui_focus_dialog '^Save Single Body Design$'
ui_step "Escape (cancel)"                  ui_key Escape
ui_focus_main
ui_expect_new "Save as Single Body cancelled" "cancelled"
[ ! -e "$WORK/Sub Single Body.mitcad" ] || ui_fail "a cancelled save wrote a file"
echo "ok   nothing written when cancelled"
ui_step "Escape (clear the selection)"     ui_key Escape

row_menu "Browser Root/Sub:1"
ui_mark
ui_step "choose Save as Single Body…"     ui_menu_choose "Save As" "$ENTRY"
ui_focus_dialog '^Save Single Body Design$'
ui_step "the proposed name (Enter)"        ui_key Return
ui_focus_main
ui_expect_new "Saved Sub as a single body: $WORK/Sub Single Body.mitcad, 3 solid(s)" \
  "written under the proposed name in the design's folder" 30
single_design "$WORK/Sub Single Body.mitcad"
grep -q '"type": "box"' "$FILE" || ui_fail "the design lost its features"
ui_step "Escape (clear the selection)"     ui_key Escape
# A modified design has a "*" after its name.
title=$(ui_window_title)
[ "$title" = "bench.mitcad - MitCad" ] || ui_fail "the save modified the design: the window's title is '$title'"
echo "ok   the design is not modified"
ui_stop_app

echo "--- 2. Floating: the root as a single body"
ui_start_app --open "$FILE" --no-native-dialogs --chrome=floating
ui_step "fit (F6)"                         ui_key F6
ui_expect_log "Browser Root/Sub:1 at" "the browser lists Sub:1"
row_menu "Browser Root"
has "$ENTRY"
ui_mark
ui_step "choose Save as Single Body…"     ui_menu_choose "$ENTRY"
ui_expect_new "Save as Single Body of the root: 4 solid(s), 0 left out" "the root's four solids are taken"
ui_step "another file"                     ui_type_path "Save Single Body Design" "$WORK/Whole.mitcad"
ui_focus_main
ui_expect_new "Saved bench as a single body: $WORK/Whole.mitcad, 4 solid(s)" "the root written" 30
single_design "$WORK/Whole.mitcad"

ui_finish "UI save as single body"
