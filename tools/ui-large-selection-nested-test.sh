#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/OcctViewer.cpp app/OcctViewer.hpp app/MainWindow.cpp app/browser
# check-all sources: app/framework/Selection.cpp app/framework/Selection.hpp tools/cli
# check-all sources: tools/ui-scripts/large-selection-occurrences.mitcad-ui app/framework/TestDriverOrbitCenter.cpp
# check-all sources: tools/ui-large-selection-lib.sh tools/ui-large-selection-test.sh
# Windows over nested repeated components (mitcad#5721, GitHub #1799),
# through the real UI, on designs mitcad-cli makes:
#   - 8 rows of 8 cells, each cell a cube in a component of its own placed
#     in a row component, seen from the top: a window over the whole view
#     and Esc, a window over each quarter, a window replaced by another and
#     Esc, the view navigated and the pointer over the middle, each answer
#     within a time limit (select_all_and_clear).
#   - The occurrences a window takes, on a reference scene of four cubes in
#     nested repeated components, by the input script
#     tools/ui-scripts/large-selection-occurrences.mitcad-ui: both
#     directions, with the default filters, Only Bodies, Only Edges and
#     Unrestricted, replacing, adding with Ctrl, clearing; each occurrence
#     checked by its path; nothing cleared comes back.
# The steps, the report (build/ui-large-selection-nested-report.txt) and
# what a slow or missing answer prints are those of
# tools/ui-large-selection-test.sh, which does the same on a pattern of
# bodies and whose functions this test sources. A test of its own
# (mitcad#6178), so that each of the two stays under 100 s.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-large-selection-nested-test.sh

source "$(dirname "$0")/ui-large-selection-test.sh"

HERE=$(cd "$(dirname "$0")" && pwd)
NESTED=$WORK/nested.mitcad
REFERENCE=$WORK/reference.mitcad

# nested_design file cells rows cell-pitch row-pitch: Asm (O1) in the root,
# Row (O2) in it, Cell (O3) in Row with a 10 mm cube (Sketch1 hidden); the
# cells 2.. beside Cell:1 along X in Row, the rows 2.. beside Row:1 along Y
# in Asm (rows 1 apart along Y when the cell pitch is 0: one column).
nested_design() {
  local file=$1 cells=$2 rows=$3 cell_pitch=$4 row_pitch=$5 i
  {
    echo '['
    echo '  {"cmd": "create_component", "name": "Asm"},'
    echo '  {"cmd": "create_component", "name": "Row"},'
    echo '  {"cmd": "create_component", "name": "Cell"},'
    echo '  {"cmd": "sketch.create"},'
    echo '  {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 10, "height": 10},'
    echo '  {"cmd": "add_feature", "def": {"type": "extrude",'
    echo '    "profiles": [{"sketch": "F1", "region": "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}"}],'
    echo '    "extent": {"type": "distance", "distance": 10}, "operation": "new_body"}},'
    echo '  {"cmd": "set_feature_visible", "uid": "F1", "visible": false},'
    echo '  {"cmd": "activate_component", "component": "Row"},'
    for i in $(seq 1 $((cells - 1))); do
      if [ "$cell_pitch" -eq 0 ]; then
        echo "  {\"cmd\": \"copy_occurrence\", \"occurrence\": \"Asm:1/Row:1/Cell:1\", \"transform\": {\"translation\": [0, $((30 * i)), 0]}},"
      else
        echo "  {\"cmd\": \"copy_occurrence\", \"occurrence\": \"Asm:1/Row:1/Cell:1\", \"transform\": {\"translation\": [$((cell_pitch * i)), 0, 0]}},"
      fi
    done
    echo '  {"cmd": "activate_component", "component": "Asm"},'
    for i in $(seq 1 $((rows - 1))); do
      echo "  {\"cmd\": \"copy_occurrence\", \"occurrence\": \"Asm:1/Row:1\", \"transform\": {\"translation\": [0, $((row_pitch * i)), 0]}},"
    done
    echo '  {"cmd": "activate_component", "component": "C0"},'
    echo '  {"cmd": "set_view_show", "construction": false}'
    echo ']'
  } > "$file.json"
  "$CLI" run "$file.json" --save "$file" > "$WORK/cli-nested.log" 2>&1 ||
    { cat "$WORK/cli-nested.log"; ui_fail "mitcad-cli (nested components)"; }
}

# 8 x 8 cells for the quarters; the reference scene's column of four: two
# cells 30 mm apart along Y in Row, two rows 60 mm apart (y 0, 30, 60, 90).
nested_design "$NESTED" 8 8 20 20
nested_design "$REFERENCE" 2 2 0 60

ui_start_display

echo "--- Nested repeated components (8 rows of 8 cells): all, the quarters, a replacement"
ui_start_app --open "$NESTED"
ui_expect_log "Opened $NESTED" "the nested components opened"
# From the top the square of cells leaves the view's sides empty, where the
# windows start.
ui_step "top view (search)"              ui_command "Top View"
ui_step "fit (F6)"                       ui_key F6
ui_wait_idle
ui_sync
select_all_and_clear "the nested components"
# The frame that picks a window draws what the pick changed, the rubber
# band, over the kept scene, not the whole scene once more (mitcad#5721).
ui_expect_log "Window pick: the scene kept, not drawn again" "a window's pick did not draw the scene again"
grep -q "Recompute failed" "$UI_LOG" && ui_fail "a recompute failed"
ui_stop_app

echo "--- The occurrences windows take over nested repeated components (input script)"
export MITCAD_TEST_INPUT=$HERE/ui-scripts/large-selection-occurrences.mitcad-ui
ui_start_app --open "$REFERENCE"
unset MITCAD_TEST_INPUT
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && ui_fail "the occurrences' input script timed out"
# On a failure the log's end with every line, so that what a window
# selected instead shows.
wait "$UI_RUNNER" || { tail -n 120 "$UI_LOG" >&2; ui_fail "the occurrences' input script failed"; }
UI_RUNNER=""
ui_expect_log "TestDriver: done" "every window took the occurrences it holds or crosses, in both directions"
report "--- the reference scene's windows:"
grep -E '^(Window pick named|Timing window pick|TestDriver: footprint)' "$UI_LOG" | sed 's/^/  /' >> "$REPORT"

echo "report: $REPORT"
ui_finish "UI large selection, nested components"
