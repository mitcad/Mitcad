#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/view/SpaceMouseSheet.hpp app/view/SpaceMouseController.cpp app/view/SpaceMouseController.hpp
# check-all sources: app/drawings/DrawingSheetView.cpp app/drawings/DrawingSheetView.hpp app/drawings/DrawingWorkspace.cpp
# check-all sources: app/drawings/MainWindowDrawings.cpp app/MainWindow.cpp app/framework/TestDriverViewCamera.cpp
# check-all sources: tools/ui-scripts/drawing-space-mouse.mitcad-ui tools/ui-scripts/drawing-blank-sheet.json
# A 3D mouse on a drawing's sheet (mitcad#3132, GitHub mitcad/Mitcad#981)
# through the real UI and the test driver's 3D mouse input, the shared
# input script tools/ui-scripts/drawing-space-mouse.mitcad-ui, on a design
# that mitcad-cli makes (tools/ui-scripts/drawing-blank-sheet.json: an A3
# drawing with a view): a push pans the sheet and a pull zooms it in while
# the 3D view under it keeps still, a turn moves nothing, Fit on the first
# button fits the sheet and Home on the second does nothing; the drawing
# closed, the 3D view moves again.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-drawing-space-mouse-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-drawing-space-mouse.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/drawing-space-mouse.mitcad-ui
"$cli" run "$here/ui-scripts/drawing-blank-sheet.json" --save "$work/sheet.mitcad" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/sheet.mitcad"
for _ in $(seq 1 600); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'drawing 3D mouse driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Drawing sheet 3D mouse motion: ' 'the 3D mouse panned and zoomed the drawing sheet'
ui_expect_log 'Drawing sheet fitted by the 3D mouse' "the 3D mouse's Fit fitted the drawing sheet"
ui_expect_log '3D mouse: view.home does nothing in a drawing' "the 3D mouse's Home did nothing in the drawing"
ui_expect_log 'TestDriver: done' 'the 3D view moved again after the drawing closed'
ui_finish 'UI drawing 3D mouse'
