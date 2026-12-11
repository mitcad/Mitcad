#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/InspectCommands.cpp app/framework/ResultRows.cpp
# check-all sources: core/model-api/src/analysis.rs core/cpp/bridge/analysis.cpp geometry/analysis tools/cli
# A planar face's Outer and Inner under its Total boundary length in
# Measure (mitcad#4132, GitHub mitcad/Mitcad#1367), through the real UI, on
# the plate mitcad-cli makes of tools/cli/tests/measure_boundary_split.json:
# 30 x 20 x 10 mm with through holes of radius 4 and 2 mm.
#   1. Floating layout, mm: the top face picked as Selection 1 and again as
#      Selection 2; each group shows Total boundary length 137.699 mm, then
#      Outer 100 mm and Inner 37.699 mm, in that order top to bottom, no
#      row cut, Area, Outer and Inner on one line each (the long Total
#      boundary length may have its value under its name, as before). A
#      side face (no holes) shows its Total boundary length 80 mm alone.
#   2. The same pair in the Docked layout (--chrome=docked).
#   3. Change Active Units to inches: Total boundary length 5.4212 in, Outer
#      3.937 in, Inner 1.4842 in in both groups.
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

"$CLI" run "$ROOT/tools/cli/tests/measure_boundary_split.json" --save "$FILE" > "$WORK/cli.log" 2>&1 ||
  { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; }

# logged_y "text": the y of the last "<text> at x,y".
logged_y() { grep -F "$1 at " "$UI_LOG" | tail -1 | sed -n 's/.* at [0-9]*,\([0-9]*\).*/\1/p'; }

# expect_group n "text" "description": the last logged rows of Selection
# n's group (a planar face) have the text (up to 6 s).
expect_group() {
  local rows=""
  for _ in $(seq 1 30); do
    rows=$(grep -F "Panel Measure result Selection $1: planar face: " "$UI_LOG" | tail -1)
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

# expect_fit layout: no result row cut; Area, Outer and Inner each on one
# line in their groups' column. Total boundary length may have its value
# under its name where the panel's line is too narrow for that long name
# and its value even after it (docs/ui-conventions.md, "Name and value rows
# keep their values on their lines", mitcad#3723: at the Floating panel's
# default width "Total boundary length 137.699 mm" needs a few pixels more
# than the line has, with or without Outer and Inner).
expect_fit() {
  local fit row
  fit=$(grep -F "Panel Measure result: " "$UI_LOG" | tail -1)
  [ -n "$fit" ] || ui_fail "$1: the result rows' fit is not logged"
  [[ $fit == *"cut:"* ]] && ui_fail "$1: a result row is cut: $fit"
  for row in "1 Area" "1 Outer" "1 Inner" "2 Area" "2 Outer" "2 Inner"; do
    [[ $fit == *"under their names:"*"$row"* ]] && ui_fail "$1: $row's value is under its name: $fit"
  done
  echo "ok   $1: no row cut; Area, Outer and Inner on one line each (${fit#*: })"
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
ui_finish "UI measure boundary split test"
