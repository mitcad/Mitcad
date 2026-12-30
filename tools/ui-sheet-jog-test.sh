#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/SheetCommands.cpp app/commands/JogFigure.cpp app/framework/NoteFigure.cpp
# check-all sources: core/model/src/features/sheet_jog.rs core/model/src/sheet/folded/jog.rs core/model/src/sheet/folded/bends.rs tools/cli
# check-all sources: tools/ui-scripts/sheet-jog.mitcad-ui tools/ui-scripts/sheet-jog.json
# Jog, a step in a sheet (mitcad#7240) through the real UI, the input
# script tools/ui-scripts/sheet-jog.mitcad-ui
# in the Floating and the Docked layout, on the design mitcad-cli makes of
# tools/ui-scripts/sheet-jog.json: a face and a
# line on it picked, the step previewed with its Offset and Angle as
# dimensions in the view; the figure that follows Measured, in light and
# dark; an Offset too small for the bends refused with a button that sets
# the least that fits; the Offset's arrow dragged; OK, and an edit from the
# timeline.
# The pictures are kept in MITCAD_UI_LOG_DIR when the check gives one, else
# in build/ (overwritten by the next run). Qt's GTK platform theme gives the
# palettes, as in ui-weld-figure-test.sh.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sheet-jog-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
# Work folder in the build tree, read after the run: its pictures are for a person
# to look at.
pictures=${MITCAD_UI_LOG_DIR:-$root/build}/ui-sheet-jog-pictures
trap 'ui_cleanup' EXIT
export QT_QPA_PLATFORMTHEME=gtk3
unset GTK_THEME MITCAD_TEST_COLOR_SCHEME
export MITCAD_TEST_INPUT=$here/ui-scripts/sheet-jog.mitcad-ui MITCAD_TEST_STEP_MS=50
ui_start_display

for layout in floating docked; do
  ui_layout_pass "$layout" || continue
  echo "=== Sheet jog, $layout"
  work=$pictures/$layout
  mkdir -p "$work"
  # Without the design locks of a run stopped while its design was open (mitcad#6030).
  ui_clear_design_locks "$work"
  file=$work/sheet-jog.mitcad
  "$cli" run "$here/ui-scripts/sheet-jog.json" --save "$file" > "$work/cli.log" 2>&1 ||
    { cat "$work/cli.log"; echo "FAIL: mitcad-cli: the design ($layout)"; exit 1; }
  export MITCAD_TEST_WORK=$work
  ui_start_app --ui=qt --no-mcp --no-recovery "--chrome=$layout" --open "$file"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$layout: the jog driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'Jog: the least offset 8 mm taken' "$layout: the least offset offered and taken"
  ui_expect_log 'Added jog, offset 10 mm (outside)' "$layout: a step from its face and line to OK"
  ui_expect_log 'Edited F5' "$layout: the step edited from the timeline"
  ui_expect_log 'TestDriver: quit' "$layout: the figure, the handle and the volumes"
  cmp -s "$work/sheet-jog-inside-light.png" "$work/sheet-jog-inside-dark.png" &&
    ui_fail "$layout: the figure's dark picture is the same as the light one"
done
echo "ok   the pictures in $pictures"
ui_finish 'UI Sheet jog'
