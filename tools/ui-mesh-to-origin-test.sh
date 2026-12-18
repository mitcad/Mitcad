#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/files core/model-api/src/import_to_origin.rs core/model-api/src/exchange.rs
# check-all sources: core/model-api/src/physical_extent.rs core/model/src/features/moves.rs tools/cli
# Insert Mesh's Move to origin (mitcad#5435, GitHub mitcad/Mitcad#1744)
# through the real UI, on an empty design mitcad-cli makes (its root
# component active, so the bodies are the root's), with an STL box of
# 40 x 20 x 40 mm whose triangles lie around (500, 300, 120) mm, from
# (480, 290, 100) to (520, 310, 140):
#   1. File > Import of the STL: Move to origin is off at first; checked,
#      the mesh comes in moved by Move1 (offset (-500, -300, -100) mm), its
#      box from (-20, -10, 0) to (20, 10, 40) mm: its X/Y middle at the
#      origin, its bottom on the XY plane; the timeline shows Move1.
#   2. One Undo takes the import and the move back together.
#   3. After a restart the dialog has Move to origin on again (remembered);
#      cleared, the mesh comes in where the file has it, with no move.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-mesh-to-origin-test.sh

source "$(dirname "$0")/ui-test-lib.sh"

CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
WORK=$(mktemp -d /tmp/mitcad-ui-mesh-to-origin.XXXXXX)
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT

# The box's corner (480, 290, 100) and its size 40 x 20 x 40 mm, its
# triangles counter-clockwise seen from outside; a vertex is given as
# 0/1 along each axis.
vertex() { echo "$((480 + 40 * $1)) $((290 + 20 * $2)) $((100 + 40 * $3))"; }
facet() {
  printf 'facet normal 0 0 0\nouter loop\nvertex %s\nvertex %s\nvertex %s\nendloop\nendfacet\n' \
    "$(vertex $1)" "$(vertex $2)" "$(vertex $3)"
}
box_stl() {
  local tri
  echo "solid scan"
  while read -r tri; do
    IFS='|' read -r a b c <<< "$tri"
    facet "$a" "$b" "$c"
  done << 'EOF'
0 0 0|0 1 0|1 1 0
0 0 0|1 1 0|1 0 0
0 0 1|1 0 1|1 1 1
0 0 1|1 1 1|0 1 1
0 0 0|1 0 0|1 0 1
0 0 0|1 0 1|0 0 1
1 0 0|1 1 0|1 1 1
1 0 0|1 1 1|1 0 1
1 1 0|0 1 0|0 1 1
1 1 0|0 1 1|1 1 1
0 1 0|0 0 0|0 0 1
0 1 0|0 0 1|0 1 1
EOF
  echo "endsolid scan"
}
box_stl > "$WORK/scan.stl"
echo '[{"comment": "An empty design for the inserted mesh."}]' > "$WORK/empty.json"
"$CLI" run "$WORK/empty.json" --save "$WORK/design.mitcad" > "$WORK/cli.log" 2>&1 ||
  { cat "$WORK/cli.log"; ui_fail "mitcad-cli run"; }

file_menu() {
  ui_key alt+f
  ui_sync
  ui_key "$1"
}
# import_mesh path: File > Import of a mesh file; the Insert Mesh dialog is
# left open with the keyboard.
import_mesh() {
  ui_mark
  ui_step "File > Import $(basename "$1")"  file_menu i
  ui_type_path 'Import' "$1"
  ui_expect_new "Insert Mesh dialog opened: unit mm" "the Insert Mesh dialog opened"
  ui_expect_new "Insert Mesh OK at" "the dialog is laid out"
  ui_focus_dialog '^Insert Mesh$'
}

ui_start_display
ui_start_app --open "$WORK/design.mitcad" --no-native-dialogs

echo "--- 1. Move to origin checked: the mesh at the origin"
import_mesh "$WORK/scan.stl"
ui_expect_new "Insert Mesh move to origin off" "Move to origin is off by default"
ui_expect_new "Insert Mesh convert to solid off" "Convert to solid is off by default"
ui_mark
ui_step "check Move to origin"             ui_click_logged "Insert Mesh move to origin"
ui_expect_new "Insert Mesh move to origin on" "Move to origin checked"
ui_step "OK"                               ui_click_logged "Insert Mesh OK"
ui_focus_main
ui_expect_new "Insert Mesh: unit mm, convert to solid off" "the dialog's choice"
ui_expect_new "Imported scan.stl as" "the mesh came in"
ui_expect_new "Insert Mesh moved scan.stl to the origin by Move1: offset (-500, -300, -100) mm" \
  "moved by one translation in the timeline"
ui_expect_new "Insert Mesh box of scan.stl: (-20, -10, 0) to (20, 10, 40) mm" \
  "its X/Y middle at the origin, its bottom at Z = 0"
ui_expect_log "Timeline Move1 at" "Move1 in the timeline"
grep -q "Recompute failed" "$UI_LOG" && ui_fail "a recompute failed"

echo "--- 2. One Undo takes the import and the move back"
ui_mark
ui_step "undo (Ctrl+Z)"                    ui_key ctrl+z
ui_expect_new "Undo: Import scan.stl" "the import and the move are one undo step"

echo "--- 3. Remembered after a restart; cleared, the mesh lands as the file has it"
ui_stop_app
ui_start_app --open "$WORK/design.mitcad" --no-native-dialogs
ui_expect_log "Opened $WORK/design.mitcad" "the design opened again"
import_mesh "$WORK/scan.stl"
ui_expect_new "Insert Mesh move to origin on" "Move to origin remembered across the restart"
ui_mark
ui_step "clear Move to origin"             ui_click_logged "Insert Mesh move to origin"
ui_expect_new "Insert Mesh move to origin off" "Move to origin cleared"
ui_step "OK"                               ui_click_logged "Insert Mesh OK"
ui_focus_main
ui_expect_new "Imported scan.stl as" "the mesh came in"
ui_wait_idle
tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -q "Insert Mesh moved" &&
  ui_fail "the mesh was moved with Move to origin cleared"
echo "ok   cleared: no move, the mesh where the file has it"

ui_finish "UI mesh to origin test"
