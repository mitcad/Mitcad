#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/InspectCommands.cpp app/framework/ResultRows.cpp app/framework/AlignedValues.cpp
# check-all sources: core/model-api/src/analysis.rs core/cpp/bridge/analysis.cpp geometry/analysis tools/cli
# A face's Outer and Inner under its Total boundary length in Measure
# (planar mitcad#4132, GitHub mitcad/Mitcad#1367; curved mitcad#4688,
# GitHub mitcad/Mitcad#1544), through the real UI, on the plate mitcad-cli
# makes of tools/cli/tests/measure_boundary_split.json: 30 x 20 x 10 mm
# with through holes of radius 4 and 2 mm; parts 4 and 5 on the quarter
# tube and plate of tools/cli/tests/measure_boundary_split_curved.json (the
# tube's outer wall a trimmed cylindrical face with two round holes).
#   1. Floating layout, mm: the top face picked as Selection 1 and again as
#      Selection 2; each group shows Total boundary length 137.699 mm, then
#      Outer 100 mm and Inner 37.699 mm, in that order top to bottom, no
#      row cut, every row on one line with the pair's and both groups'
#      numbers on one decimal axis, or every value under its name where the
#      panel is too narrow for that, never some rows only (mitcad#4540). A
#      side face (no holes) shows its Total boundary length 80 mm alone.
#   2. The same pair in the Docked layout (--chrome=docked).
#   3. Change Active Units to inches: Total boundary length 5.4212 in, Outer
#      3.937 in, Inner 1.4842 in in both groups.
#   4. The reported pair, mm: the plate's top face as Selection 1 and the
#      tube's perforated wall as Selection 2, then the other way round; the
#      wall's group (cylindrical face) shows Total boundary length
#      316.105 mm, then Outer 237.08 mm and Inner 79.025 mm, in either
#      selection, the plate's its 137.699, 100 and 37.699 mm.
#   5. The same in inches: the wall 12.4451 in, 9.3338 in, 3.1112 in.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-measure-boundary-split-test.sh

source "$(dirname "$0")/ui-test-lib.sh"

ROOT=$(cd "$(dirname "$0")/.." && pwd)
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "$ROOT/build/ui-measure-boundary-split.XXXXXX")
trap 'ui_cleanup; rm -rf "$WORK"' EXIT
FILE=$WORK/plate.mitcad
TOP='face F1.b0/F1:top'
SIDE='face F1.b0/F1:side0'
CURVED_FILE=$WORK/tube.mitcad
PLATE_TOP='face F7.b0/F7:top'
WALL='face F1.b0/F1:side0'

"$CLI" run "$ROOT/tools/cli/tests/measure_boundary_split.json" --save "$FILE" > "$WORK/cli.log" 2>&1 ||
  { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; }
"$CLI" run "$ROOT/tools/cli/tests/measure_boundary_split_curved.json" --save "$CURVED_FILE" > "$WORK/cli-curved.log" 2>&1 ||
  { cat "$WORK/cli-curved.log"; ui_fail "mitcad-cli (curved)"; }

# logged_y "text": the y of the last "<text> at x,y".
logged_y() { grep -F "$1 at " "$UI_LOG" | tail -1 | sed -n 's/.* at [0-9]*,\([0-9]*\).*/\1/p'; }

# expect_group n "text" "description" [kind]: the last logged rows of
# Selection n's group (a planar face, or the kind given) have the text (up
# to 6 s).
expect_group() {
  local rows="" kind=${4:-planar face}
  for _ in $(seq 1 30); do
    rows=$(grep -F "Panel Measure result Selection $1: $kind: " "$UI_LOG" | tail -1)
    [[ $rows == *"$2"* ]] && break
    sleep 0.2
  done
  [[ $rows == *"$2"* ]] || ui_fail "$3: '$2' not in Selection $1's group: $rows"
  echo "ok   $3"
}

# expect_order n: Selection n's Total boundary length, Outer and Inner laid
# out in that order top to bottom, when its rows are in the panel's sight.
expect_order() {
  local total outer inner
  total=$(logged_y "Panel Measure result $1 Total boundary length")
  outer=$(logged_y "Panel Measure result $1 Outer")
  inner=$(logged_y "Panel Measure result $1 Inner")
  if [ "$1" != 1 ] && { [ -z "$total" ] || [ -z "$outer" ] || [ -z "$inner" ]; }; then
    echo "ok   Selection $1's rows below the panel's sight (their order is the logged one)"
    return
  fi
  [ -n "$total" ] && [ -n "$outer" ] && [ -n "$inner" ] ||
    ui_fail "a row is not laid out: Total boundary length $total, Outer $outer, Inner $inner"
  [ "$total" -lt "$outer" ] && [ "$outer" -lt "$inner" ] ||
    ui_fail "Outer and Inner not under the total: Total boundary length $total, Outer $outer, Inner $inner"
  echo "ok   Selection $1: Outer and Inner under Total boundary length"
}

# expect_fit layout: no result row cut; the card's rows either all on one
# line, their numbers on one decimal axis, or all with their values under
# their names, never some rows only (docs/ui-conventions.md, "Numbers on a
# decimal axis", mitcad#4540: one name column and one axis for the whole
# card; at the Floating panel's default width "Total boundary length"
# wraps inside the name column, and a card too narrow even for that has
# every value under its name).
expect_fit() {
  local fit shown under count axis
  fit=$(grep -F "Panel Measure result: " "$UI_LOG" | tail -1)
  [ -n "$fit" ] || ui_fail "$1: the result rows' fit is not logged"
  [[ $fit == *"cut:"* ]] && ui_fail "$1: a result row is cut: $fit"
  shown=$(sed -n 's/^Panel Measure result: \([0-9]*\) rows, .*/\1/p' <<< "$fit")
  if [[ $fit == *"under their names: "* ]]; then
    under=${fit#*under their names: }
    under=${under%%;*}
    count=$(($(grep -o ", " <<< "$under" | wc -l) + 1))
    [ "$count" = "$shown" ] || ui_fail "$1: only some rows have their values under their names: $fit"
    echo "ok   $1: no row cut; every value under its name (${fit#*: })"
    return
  fi
  axis=$(grep -F "Panel Measure result decimal axis x " "$UI_LOG" | tail -1)
  [[ $axis =~ ^Panel\ Measure\ result\ decimal\ axis\ x\ [0-9]+,\ units\ x\ [0-9]+:\ .*1\ Area.*2\ Area ]] ||
    ui_fail "$1: the rows are not on one decimal axis with one units' column: $axis"
  echo "ok   $1: no row cut; one line each, the numbers on one axis (${axis#*: })"
}

# measure_pair layout total outer inner: Measure with the top face picked
# twice, its groups' boundary rows checked, Measure cancelled.
measure_pair() {
  local rows="Total boundary length = $2, Outer = $3, Inner = $4"
  ui_mark
  ui_step "measure (I)"                    ui_key i
  ui_expect_new "Command Measure started" "$1: Measure started"
  ui_expect_new "Pick places:" "$1: where the faces are picked"
  ui_step "pick the top face"              ui_click_pick "$TOP"
  ui_expect_new "Measure Selection 1: 1 face" "$1: the top face is Selection 1"
  expect_group 1 "$rows" "$1: Selection 1 shows $rows"
  ui_mark
  ui_step "pick the top face again"        ui_click_pick "$TOP"
  ui_expect_new "Measure Selection 2: 1 face" "$1: the top face is Selection 2 too"
  ui_expect_new "Panel Measure result Selection 2: planar face: " "$1: Selection 2's group"
  expect_group 2 "$rows" "$1: Selection 2 shows $rows"
  expect_group 1 "$rows" "$1: Selection 1 still shows them"
  ui_sync
  expect_order 1
  expect_order 2
  expect_fit "$1"
  ui_step "cancel (Esc)"                   ui_key Escape
  ui_expect_new "Command Measure cancelled" "$1: Measure cancelled"
}

ui_start_display
ui_start_app --open "$FILE"
ui_expect_log "Timeline Box1 at" "the timeline is logged"
ui_step "fit (F6)"                         ui_key F6

echo "--- 1. Floating layout, in mm"
measure_pair "Floating" "137.699 mm" "100 mm" "37.699 mm"
ui_mark
ui_step "measure (I)"                      ui_key i
ui_expect_new "Command Measure started" "Measure started"
ui_expect_new "Pick places:" "where the faces are picked"
ui_step "pick a side face"                 ui_click_pick "$SIDE"
ui_expect_new "Measure Selection 1: 1 face" "the side face picked"
expect_group 1 "Total boundary length = 80 mm" "the side face's total"
grep -F "Panel Measure result Selection 1: planar face: " "$UI_LOG" | tail -1 | grep -qE "Outer =|Inner =" &&
  ui_fail "a face without holes shows Outer or Inner: $(grep -F "Panel Measure result Selection 1" "$UI_LOG" | tail -1)"
echo "ok   no Outer or Inner without holes"
ui_step "cancel (Esc)"                     ui_key Escape
ui_expect_new "Command Measure cancelled" "Measure cancelled"

echo "--- 2. Docked layout"
ui_stop_app
ui_start_app --open "$FILE" --chrome=docked
ui_expect_log "Timeline Box1 at" "the timeline is logged"
ui_step "fit (F6)"                         ui_key F6
measure_pair "Docked" "137.699 mm" "100 mm" "37.699 mm"

echo "--- 3. In inches"
ui_sync
ui_mark
ui_step "Change Active Units (search)"     ui_command "Change Active Units"
ui_expect_new "Units dialog opened: mm (mm | cm | m | in | ft)" "the design is in millimetres"
ui_focus_dialog '^Units$'
ui_step "in (Down Down Down)"              ui_key Down Down Down
ui_step "OK (Enter)"                       ui_key Return
ui_focus_main
ui_expect_new "Units: in" "the design is in inches now"
measure_pair "Inches" "5.4212 in" "3.937 in" "1.4842 in"

grep -q "Recompute failed" "$UI_LOG" && ui_fail "a recompute failed"

# measure_curved unit plate_rows wall_rows: Measure with the plate's top
# face and the tube's perforated wall picked as Selections 1 and 2, then
# the wall and the plate's top face (mitcad#4688): each group shows its
# Total boundary length, Outer and Inner, the wall's in either selection.
measure_curved() {
  ui_mark
  ui_step "measure (I)"                    ui_key i
  ui_expect_new "Command Measure started" "$1: Measure started"
  ui_expect_new "Pick places:" "$1: where the faces are picked"
  ui_step "pick the plate's top face"      ui_click_pick "$PLATE_TOP"
  ui_expect_new "Measure Selection 1: 1 face" "$1: the plate's top face is Selection 1"
  ui_mark
  ui_step "pick the tube's wall"           ui_click_pick "$WALL"
  ui_expect_new "Measure Selection 2: 1 face" "$1: the tube's wall is Selection 2"
  expect_group 1 "$2" "$1: the planar face as Selection 1 shows $2"
  expect_group 2 "$3" "$1: the curved face as Selection 2 shows $3" "cylindrical face"
  ui_sync
  expect_order 2
  expect_fit "$1"
  ui_step "cancel (Esc)"                   ui_key Escape
  ui_expect_new "Command Measure cancelled" "$1: Measure cancelled"
  ui_mark
  ui_step "measure (I)"                    ui_key i
  ui_expect_new "Command Measure started" "$1: Measure started again"
  ui_expect_new "Pick places:" "$1: where the faces are picked again"
  ui_step "pick the tube's wall"           ui_click_pick "$WALL"
  ui_expect_new "Measure Selection 1: 1 face" "$1: the tube's wall is Selection 1"
  expect_group 1 "$3" "$1: the curved face as Selection 1 shows $3" "cylindrical face"
  ui_mark
  ui_step "pick the plate's top face"      ui_click_pick "$PLATE_TOP"
  ui_expect_new "Measure Selection 2: 1 face" "$1: the plate's top face is Selection 2"
  expect_group 2 "$2" "$1: the planar face as Selection 2 shows $2"
  expect_group 1 "$3" "$1: the curved face still shows $3" "cylindrical face"
  ui_sync
  expect_order 1
  expect_fit "$1"
  ui_step "cancel (Esc)"                   ui_key Escape
  ui_expect_new "Command Measure cancelled" "$1: Measure cancelled again"
}

echo "--- 4. A curved face with holes beside a planar one, in mm"
ui_stop_app
ui_start_app --open "$CURVED_FILE"
ui_expect_log "Timeline Cylinder1 at" "the timeline is logged"
ui_step "fit (F6)"                         ui_key F6
measure_curved "Curved" \
  "Total boundary length = 137.699 mm, Outer = 100 mm, Inner = 37.699 mm" \
  "Total boundary length = 316.105 mm, Outer = 237.08 mm, Inner = 79.025 mm"

echo "--- 5. The curved face in inches"
ui_sync
ui_mark
ui_step "Change Active Units (search)"     ui_command "Change Active Units"
ui_expect_new "Units dialog opened: mm (mm | cm | m | in | ft)" "the design is in millimetres"
ui_focus_dialog '^Units$'
ui_step "in (Down Down Down)"              ui_key Down Down Down
ui_step "OK (Enter)"                       ui_key Return
ui_focus_main
ui_expect_new "Units: in" "the design is in inches now"
measure_curved "Curved, inches" \
  "Total boundary length = 5.4212 in, Outer = 3.937 in, Inner = 1.4842 in" \
  "Total boundary length = 12.4451 in, Outer = 9.3338 in, Inner = 3.1112 in"

grep -q "Recompute failed" "$UI_LOG" && ui_fail "a recompute failed"
ui_finish "UI measure boundary split test"
