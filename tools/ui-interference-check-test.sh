#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/InspectCommands.cpp app/commands/InterferenceResult.cpp app/framework/CommandSession.cpp app/framework/Command.hpp
# check-all sources: app/browser app/MainWindow.cpp core/model/src/document/analyses.rs core/model/src/file/v2.rs
# check-all sources: core/model-api/src/analysis.rs tools/cli tools/ui-scripts/interference-check.json
# check-all sources: tools/ui-scripts/interference-check.mitcad-ui tools/ui-scripts/interference-check-reopen.mitcad-ui
# check-all sources: tools/ui-scripts/interference-display.json tools/ui-scripts/interference-display.mitcad-ui
# check-all sources: tools/ui-scripts/interference-display-restart.mitcad-ui app/OcctViewer.cpp
# check-all sources: app/framework/ResultRows.cpp app/framework/CommandPanel.cpp app/MainWindowVisibility.cpp
# check-all sources: tools/ui-scripts/interference-threads.json tools/ui-scripts/interference-threads.mitcad-ui
# check-all sources: core/model-api/src/thread_joints.rs core/model/src/thread_mates.rs core/model/src/document/cosmetic_threads.rs
# check-all sources: core/model/src/document/thread_ends.rs core/model/src/document/threads.rs
# Interference's display and rows (mitcad#5423), interference-display.mitcad-ui
# and interference-display-restart.mitcad-ui on five blocks made of
# tools/ui-scripts/interference-display.json: the overlap wholly inside a
# plate seen through it in the Interference role (light and dark), a row's
# overlap stronger while hovered and chosen (its two bodies selected), the
# rows sorted by volume, Isolate and Unisolate outside the check's undo
# range (one undo step each, the check none), and the
# Floating Command card dragged wider and kept at the next start.
# Mating cosmetic threads (mitcad#6575), interference-threads.mitcad-ui on
# the plate and rods of tools/ui-scripts/interference-threads.json, Docked
# and Floating: the mismatch listed, the threaded joint counted and listed,
# Recognize Threads off, and both checks as saved.
# Interference checks kept in the Analysis folder (mitcad#2664) through the
# real UI, the shared input scripts
# tools/ui-scripts/interference-check.mitcad-ui and
# interference-check-reopen.mitcad-ui (also run by
# tools/ui-windows-interference-check-test.ps1 and
# tools/ui-macos-interference-check-test.sh) on four blocks mitcad-cli makes
# of tools/ui-scripts/interference-check.json. Inspect > Interference of
# Body1 and Body2 (500 mm3) is kept as Interference1, a check of every body
# as Interference2; opened again from the browser they run on their bodies:
# none once Body2 is raised clear, Body4 checked by Interference2 once it is
# brought in, the bodies' volumes and the undo history left as they were.
# Saved (checked in the file here) and opened again, Interference1 runs on
# its saved bodies; with Body2 deleted its gone body is marked and said,
# removed, Body3 picked, and kept (checked in the file here). The pictures
# stay in the work folder (build/ui-interference-check${UI_PASS_SUFFIX-}, overwritten by the
# next run; one is copied to the path given).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-interference-check-test.sh [screenshot.png]
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
shot=${1:-}
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
work=$root/build/ui-interference-check${UI_PASS_SUFFIX-}
mkdir -p "$work"
# Without the design locks of a run stopped while its design was open (mitcad#6030).
ui_clear_design_locks "$work"
trap 'ui_cleanup' EXIT
file=$work/interference-check.mitcad
"$cli" run "$here/ui-scripts/interference-check.json" --save "$file" > "$work/cli.log" 2>&1 ||
  { cat "$work/cli.log"; echo "FAIL: mitcad-cli: the four blocks"; exit 1; }
display=$work/interference-display.mitcad
"$cli" run "$here/ui-scripts/interference-display.json" --save "$display" > "$work/cli-display.log" 2>&1 ||
  { cat "$work/cli-display.log"; echo "FAIL: mitcad-cli: the five blocks"; exit 1; }
for layout in docked floating; do
  ui_layout_pass "$layout" || continue
  "$cli" run "$here/ui-scripts/interference-threads.json" --save "$work/interference-threads-$layout.mitcad" \
    > "$work/cli-threads.log" 2>&1 || { cat "$work/cli-threads.log"; echo "FAIL: mitcad-cli: the threaded rods"; exit 1; }
done
export MITCAD_TEST_WORK=$work
ui_start_display

# run_phase <script> [design [app arguments...]]: one of the shared scripts
# on the design (the four blocks unless given), Docked unless the arguments
# choose a layout.
run_phase() {
  local phase=$1
  local design=${2:-$file}
  export MITCAD_TEST_INPUT=$here/ui-scripts/$phase.mitcad-ui
  shift $(($# < 2 ? $# : 2))
  ui_start_app --ui=qt --no-mcp --open "$design" "$@"
  for _ in $(seq 1 1500); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$phase: driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'TestDriver: done' "$phase: the shared steps"
}

run_phase interference-check
ui_expect_log 'Inspect Interference: Body1 x Body2: 500' 'Body1 and Body2 share 500 mm3'
ui_expect_log 'Kept Interference as Interference1' 'the check of two bodies kept'
ui_expect_log 'Kept Interference as Interference2' 'the check of every body kept'
ui_expect_log 'Editing analysis Interference1 with Interference' 'opened again from the browser'
ui_expect_log 'Inspect Interference: none' 'none once Body2 is raised clear'
analyses=$(jq -c '[.analyses[] | {name, type, bodies, visible}]' "$file") || ui_fail "cannot read $file"
[ "$analyses" = '[{"name":"Interference1","type":"interference","bodies":["F2.b0","F4.b0"],"visible":false},{"name":"Interference2","type":"interference","bodies":null,"visible":false}]' ] ||
  ui_fail "the saved checks: $analyses"
echo "ok   both checks are in the saved file"

run_phase interference-check-reopen
ui_expect_log 'Panel Interference bodies: 2 selected, 1 missing' 'the gone body marked'
ui_expect_log 'Edited analysis Interference1' 'the check kept with its new bodies'
bodies=$(jq -c '[.analyses[] | select(.name == "Interference1") | .bodies]' "$file") || ui_fail "cannot read $file"
[ "$bodies" = '[["F2.b0","F6.b0"]]' ] || ui_fail "Interference1's saved bodies: $bodies"
echo "ok   Interference1 saved with Body1 and Body3"
for picture in interference-check.png interference-check-clear.png interference-check-gone.png; do
  [ -s "$work/$picture" ] || ui_fail "no picture $picture"
done
echo "ok   pictures: $work/interference-check.png, $work/interference-check-gone.png"

run_phase interference-display "$display" --chrome=floating
ui_expect_log 'View interference drawn over the bodies: transparency 0.2, topmost 1' 'the overlaps over the bodies'
ui_expect_log 'Panel Interference result Body1 × Body2 chosen: body F2.b0, body F4.b0' 'a row chosen'
ui_expect_log 'Panel Interference result sorted: smallest first' 'sorted by volume'
ui_expect_log 'Unisolated (during Interference)' 'Isolate and Unisolate during the check'
grep -qE '^Command card width [0-9]+ remembered$' "$UI_LOG" || ui_fail "the card's width was not remembered"
echo "ok   the card dragged wider"
for picture in interference-display.png interference-display-dark.png interference-display-chosen.png; do
  [ -s "$work/$picture" ] || ui_fail "no picture $picture"
done
echo "ok   pictures: $work/interference-display.png, $work/interference-display-dark.png"

run_phase interference-display-restart "$display" --chrome=floating
grep -qE '^Command card width [0-9]+ [(]remembered, at least [0-9]+[)]$' "$UI_LOG" ||
  ui_fail "the card's width was not read back at the start"
echo "ok   the card's width read back at the start"

for layout in docked floating; do
  ui_layout_pass "$layout" || continue
  threads=$work/interference-threads-$layout.mitcad
  run_phase interference-threads "$threads" --chrome=$layout
  ui_expect_log 'Kept Interference as Interference2' "the threads recognised, $layout"
  kept=$(jq -c '[.analyses[] | [.name, .threads]]' "$threads") || ui_fail "cannot read $threads"
  [ "$kept" = '[["Interference1",false],["Interference2",null]]' ] || ui_fail "the saved checks, $layout: $kept"
  [ -s "$work/interference-threads-shown.png" ] || ui_fail "no picture interference-threads-shown.png"
  echo "ok   Recognize Threads is in the saved file, $layout"
done
[ -n "$shot" ] && cp "$work/interference-check-gone.png" "$shot"
ui_finish 'UI interference check test'
