#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/sketch/EditTools.cpp app/sketch/KeepSelection.cpp app/sketch/KeepSelection.hpp
# check-all sources: app/sketch/SketchPalette.cpp app/sketch/SketchPalette.hpp app/sketch/SketchController.cpp
# check-all sources: app/sketch/SketchPreferences.cpp app/sketch/SketchPreferences.hpp app/view/ViewController.cpp
# check-all sources: app/commands/SketchCommands.cpp app/framework/TestDriver.cpp tools/cli
# check-all sources: tools/ui-scripts/sketch-clear-selection.mitcad-ui
# check-all sources: tools/ui-scripts/sketch-clear-selection-restart.mitcad-ui
# check-all sources: tools/ui-scripts/sketch-keep-selection.json
# The Sketch Palette's Keep Selection (mitcad#4537, GitHub
# mitcad/Mitcad#1543) through the real UI, in the Floating and the Docked
# layout, two starts of MitCad each sharing the test's settings folder, on
# new copies of the design tools/ui-scripts/sketch-keep-selection.json
# makes:
#   1. sketch-clear-selection.mitcad-ui: on by default; unchecked on the
#      palette it shows unchecked in Preferences › Sketch, checked there
#      the palette shows it checked; off, two lines made equal by Shift+E
#      and by the command (with Click adds to the selection in sketches on)
#      leave nothing selected and the next click starts a new selection;
#      Tangent started from part of what it takes gives nothing back;
#      Construction (X) on a selected line clears the selection.
#   2. sketch-clear-selection-restart.mitcad-ui, a new MitCad: still
#      unchecked on the palette and in Preferences; checked again, two
#      lines made equal stay selected and Construction (X) takes both.
# In both layouts the box shares Construction (X)'s row (the Settings
# section is no taller) and no palette row is cut.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sketch-clear-selection-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-sketch-clear-selection.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
ui_start_display

# run <layout> <script>: one MitCad with the script on a new copy of the
# fixture, ENTER_SKETCH replaced by the activation of Sketch1's row.
run() {
  local layout=$1 script=$2
  export MITCAD_TEST_INPUT=$work/$layout-$script.mitcad-ui
  sed "s/^ENTER_SKETCH$/dblclick-logged '^Timeline Sketch1 at '/" \
    "$here/ui-scripts/$script.mitcad-ui" > "$MITCAD_TEST_INPUT"
  "$cli" run "$here/ui-scripts/sketch-keep-selection.json" --save "$work/$layout-$script.mitcad" || exit 1
  ui_start_app --ui=qt --no-mcp "--chrome=$layout" --open "$work/$layout-$script.mitcad"
  for _ in $(seq 1 1200); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$layout, $script: the driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; ui_fail "$layout, $script: MitCad failed"; exit 1; }
  UI_RUNNER=""
}

# same_row <layout>: Keep Selection's box beside Construction (X)'s, on its
# row, and no palette row cut.
same_row() {
  local construction keep cut
  construction=$(grep -oE '^Palette paletteConstruction at -?[0-9]+,-?[0-9]+' "$UI_LOG" | tail -1 | sed 's/.*,//')
  keep=$(grep -oE '^Palette paletteKeepSelection at -?[0-9]+,-?[0-9]+' "$UI_LOG" | tail -1 | sed 's/.*,//')
  [ -n "$construction" ] && [ -n "$keep" ] || ui_fail "$1: the palette's boxes were not logged"
  [ "${construction:-0}" -eq "${keep:-1}" ] ||
    ui_fail "$1: Keep Selection at y $keep, Construction (X) at y $construction: not on one row"
  echo "ok   $1: Keep Selection on Construction (X)'s row (y $keep)"
  cut=$(grep '^Palette rows cut: ' "$UI_LOG" | tail -1)
  case $cut in
    'Palette rows cut: none'*) ;;
    *) ui_fail "$1: ${cut:-no palette rows logged}" ;;
  esac
  echo "ok   $1: no palette row cut"
}

for layout in floating docked; do
  ui_layout_pass "$layout" || continue
  echo "=== Keep Selection off, $layout"
  run "$layout" sketch-clear-selection
  ui_expect_log 'Palette: Keep selection unchecked' "$layout: unchecked on the palette"
  ui_expect_log 'Preferences: keep the selection after a constraint on' \
    "$layout: checked in Preferences, the palette follows"
  ui_expect_log 'Equal added: the selection is cleared' "$layout: Shift+E on two lines leaves nothing selected"
  ui_expect_log 'Tangent gives back the selection: none' "$layout: a tool started from the selection gives nothing back"
  ui_expect_log 'Construction: the selection is cleared' "$layout: Construction (X) clears the selection"
  ui_expect_log 'TestDriver: done' "$layout: Keep Selection off, the selection cleared after each constraint"
  same_row "$layout"

  echo "=== Keep Selection after a restart, $layout"
  run "$layout" sketch-clear-selection-restart
  ui_expect_log 'Palette: Keep selection checked' "$layout: unchecked after the restart, checked again"
  ui_expect_log 'TestDriver: done' "$layout: on again, Equal and Construction (X) on one kept selection"
  same_row "$layout"
done
ui_finish 'UI sketch Keep Selection'
