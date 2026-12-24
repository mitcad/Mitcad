#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/sketch/SketchItemList.cpp app/sketch/SketchItemList.hpp
# check-all sources: app/sketch/SketchController.cpp app/sketch/SketchController.hpp app/sketch/SketchReveal.cpp
# check-all sources: app/sketch/SketchModel.cpp app/sketch/DrawTools.cpp app/MainWindow.cpp
# check-all sources: app/commands/EqualSpacingCommands.cpp
# check-all sources: app/framework/TestDriver.cpp tools/cli core/sketch core/model-api/src/sketch.rs
# check-all sources: tools/ui-scripts/sketch-item-list.mitcad-ui tools/ui-scripts/sketch-item-list.json
# check-all sources: tools/ui-scripts/sketch-item-list-reach.mitcad-ui tools/ui-scripts/sketch-item-list-reach.json
# check-all sources: tools/ui-scripts/sketch-item-list-reach-docked.mitcad-ui app/framework/TestDriverPointer.cpp
# Sketch mode's list of the sketch's work steps in the timeline's place
# (mitcad#1750, mitcad#2089) in the Qt frontend on macOS: the shared steps
# tools/ui-scripts/sketch-item-list.mitcad-ui on the design mitcad-cli makes
# (tools/ui-scripts/sketch-item-list.json), in the Docked and the Floating
# layout: the steps as cells, their hover list, the error badge, Delete
# from a cell, a pattern's step opening Edit Pattern on a double-click and
# Edit Pattern and Free Pattern on a right-click, an Equal Spacing step
# opening Edit Equal Spacing on a double-click and offering it on a
# right-click (mitcad#2099), and a sketch saved
# without steps. Then the reach scripts on the design
# tools/ui-scripts/sketch-item-list-reach.json makes (mitcad#5801,
# mitcad#5878): tools/ui-scripts/sketch-item-list-reach-docked.mitcad-ui
# (Docked, the Browser left and right) and sketch-item-list-reach.mitcad-ui
# (Floating, with the Timeline in Separate Window too): a step's list right
# above its cell, reached through the gap, its row hovered and selected,
# every list's logged place checked. As tools/ui-sketch-item-list-test.sh (Linux) and
# tools/ui-windows-sketch-item-list-test.ps1 (Windows).
# Usage: bash tools/ui-macos-sketch-item-list-test.sh <app> <mitcad-cli> [out directory]
set -u
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=tools/ui-macos-lib.sh
. "$here/ui-macos-lib.sh"
if [ $# -lt 2 ] || [ $# -gt 3 ]; then
  echo "usage: $0 <app> <mitcad-cli> [out directory]" >&2
  exit 2
fi
cli=$2
ui_init "$1" "${3:-ui-macos-sketch-item-list}"
export MITCAD_TEST_WORK=$UI_OUT/files
mkdir -p "$MITCAD_TEST_WORK"
"$cli" run "$here/ui-scripts/sketch-item-list.json" --save "$MITCAD_TEST_WORK/items.mitcad" \
  > "$UI_OUT/setup.log" 2>&1 || { cat "$UI_OUT/setup.log" >&2; exit 1; }
"$cli" run "$here/ui-scripts/sketch-item-list-reach.json" --save "$MITCAD_TEST_WORK/reach.mitcad" \
  >> "$UI_OUT/setup.log" 2>&1 || { cat "$UI_OUT/setup.log" >&2; exit 1; }
UI_TIMEOUT=300

# Each hover list's place (mitcad#5801), as tools/ui-sketch-item-list-test.sh
# checks it, from "Sketch step <key> hover list at x,y wxh, above|below its
# cell at x,y wxh, within x,y wxh": over the whole width of its cell, 4 px
# from it on its side, and inside the room it may take.
check_lists() {
  local verdict
  verdict=$(awk '
    / hover list at .* its cell at .* within / {
      split($7, l, ","); split($8, ls, "x"); split($13, c, ","); split($14, cs, "x")
      split($16, r, ","); split($17, rs, "x")
      lw = ls[1] + 0; lh = ls[2] + 0; cw = cs[1] + 0; ch = cs[2] + 0; rw = rs[1] + 0; rh = rs[2] + 0
      gap = $9 == "above" ? c[2] - (l[2] + lh) : l[2] - (c[2] + ch)
      if (l[1] > c[1] || l[1] + lw < c[1] + cw) { print $3 ": the list not over the whole cell: " $0; bad = 1 }
      if (gap < 0 || gap > 4) { print $3 ": " gap " px between the cell and the list: " $0; bad = 1 }
      if (l[1] < r[1] || l[2] < r[2] || l[1] + lw > r[1] + rw || l[2] + lh > r[2] + rh) {
        print $3 ": the list out of its room: " $0; bad = 1
      }
      lists++
    }
    END { if (!lists) print "no hover list places logged"; else if (!bad) print "ok" }' "$UI_LOG_FILE")
  if [ "$verdict" = ok ]; then
    ui_pass "$1: each hover list over the whole of its cell, right beside it, in its room"
  else
    ui_fail "$1: $verdict"
  fi
}
for chrome in docked floating; do
  MITCAD_TEST_INPUT=$here/ui-scripts/sketch-item-list.mitcad-ui \
    ui_run_app "sketch-item-list-$chrome" --ui=qt --no-recovery --no-mcp --chrome=$chrome \
    --open "$MITCAD_TEST_WORK/items.mitcad"
  ui_expect_log "Sketch item list in the timeline's place" "$chrome: the step list in the timeline's place"
  ui_expect_log ' add_dimension x1' "$chrome: the dimension as one step"
  ui_expect_log ' \[error\]' "$chrome: the conflict badge on its step"
  ui_expect_log 'double-clicked: pattern$' "$chrome: a pattern's step opens Edit Pattern"
  ui_expect_log 'menu: Edit Pattern [|] Free Pattern$' "$chrome: a pattern's step's menu"
  ui_expect_log '^Freed pattern k' "$chrome: Free Pattern from the step's menu"
  ui_expect_log 'double-clicked: equal spacing$' "$chrome: an Equal Spacing step opens Edit Equal Spacing"
  ui_expect_log '^Edited equal spacing k' "$chrome: the spacing edited from its step"
  ui_expect_log 'menu: Edit Equal Spacing$' "$chrome: an Equal Spacing step's menu"
  ui_expect_log 'double-clicked: nothing$' "$chrome: the original's step opens nothing"
  ui_expect_log 'Timeline back in its place' "$chrome: the timeline back after the sketch"
  ui_expect_log 'TestDriver: done' "$chrome: the steps listed, hovered, selected, deleted and edited"
  ui_expect_no_log 'TestDriver: FAIL|OCCT view event failed' "$chrome: all assertions passed"
done
# A step's list reached straight from its cell (mitcad#5801, mitcad#5878):
# the scripts the Linux test runs, Docked (the Browser left and right) and
# Floating (with the Timeline in Separate Window too); both Sketch steps
# settings.
for chrome in docked floating; do
  script=sketch-item-list-reach.mitcad-ui
  [ "$chrome" = docked ] && script=sketch-item-list-reach-docked.mitcad-ui
  MITCAD_TEST_INPUT=$here/ui-scripts/$script \
    ui_run_app "sketch-item-list-reach-$chrome" --ui=qt --no-recovery --no-mcp --chrome=$chrome \
    --open "$MITCAD_TEST_WORK/reach.mitcad"
  ui_expect_log 's5 add_constraint x1, s6 add_dimension x1' "$chrome: the Coincident and the Sketch Dimension as steps of their own"
  ui_expect_log 'Sketch step s5 hover list gap at ' "$chrome: the gap between the Coincident's cell and its list"
  ui_expect_log '^Sketch step item k111 clicked$' "$chrome: the Coincident selected from its row, reached through the gap"
  ui_expect_log 'Sketch step s6 hover list: ' "$chrome: the next cell's own list"
  ui_expect_log 'Sketch steps of Sketch1 above the timeline \(over the view\)' "$chrome: the steps above the timeline"
  if [ "$chrome" = floating ]; then
    ui_expect_log '^Timeline in its own window: ' "$chrome: the steps in the Timeline's own window"
    ui_expect_log 'TestDriver: pointer window timelineWindow' "$chrome: the pointer in the Timeline's own window"
    ui_expect_log '^Timeline back in the design window$' "$chrome: the Timeline back in the design window"
  fi
  ui_expect_log 'TestDriver: done' "$chrome: every list reached straight from its cell"
  ui_expect_no_log 'TestDriver: FAIL|OCCT view event failed' "$chrome reach: all assertions passed"
  check_lists "$chrome reach"
done
if [ "$UI_FAILURES" -gt 0 ]; then
  echo "FAIL: sketch step list; evidence in $UI_OUT"
  exit 1
fi
echo "PASS: sketch step list; evidence in $UI_OUT"
