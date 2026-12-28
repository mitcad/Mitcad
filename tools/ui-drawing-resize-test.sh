#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings/DrawingWorkspace.cpp app/drawings/MainWindowDrawings.cpp app/view/VersionWatermark.cpp
# check-all sources: app/files/StartPage.cpp app/MainWindowStart.cpp app/OcctViewer.cpp
# check-all sources: app/OcctViewerCubeNavigate.cpp app/OcctViewerCubePlace.cpp
# check-all sources: app/framework/FloatingLayout.cpp app/framework/TestDriverEnvironment.cpp tools/cli
# check-all sources: tools/ui-scripts/drawing-resize.mitcad-ui tools/ui-scripts/drawing-blank-sheet.json
# The window resized while a drawing is open (mitcad#6380) through the real
# UI, the shared input script tools/ui-scripts/drawing-resize.mitcad-ui
# (also run by tools/ui-windows-drawing-resize-test.ps1) on a design that
# mitcad-cli makes (tools/ui-scripts/drawing-blank-sheet.json), in the
# Floating and the Docked layout, whose rows and docks place the view's
# controls in ways of their own: none of the orientation cube's controls
# comes above the drawing while the window is resized, maximized and
# restored, the version watermark stays above the sheet, the controls work
# after Close Drawing, and a drawing made from the Start page opens.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-drawing-resize-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-drawing-resize.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_INPUT=$here/ui-scripts/drawing-resize.mitcad-ui
"$cli" run "$here/ui-scripts/drawing-blank-sheet.json" --save "$work/resize.mitcad" || exit 1
ui_start_display

for chrome in floating docked; do
  ui_layout_pass "$chrome" || continue
  ui_start_app --ui=qt --no-mcp --chrome="$chrome" --open "$work/resize.mitcad"
  for _ in $(seq 1 600); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$chrome: the driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; ui_fail "$chrome: the driver failed"; exit 1; }
  ui_expect_log 'TestDriver: Drawing on top: ' "$chrome: nothing above the drawing while the window is resized"
  ui_expect_log 'TestDriver: done' "$chrome: the cube's buttons work after Close Drawing, a drawing opens from the Start page"
done
ui_finish 'UI drawing: the window resized'
