#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/files/StartPage.cpp app/MainWindowStart.cpp app/OcctViewer.cpp
# check-all sources: app/OcctViewerCubeNavigate.cpp app/OcctViewerCubePlace.cpp app/view/VersionWatermark.cpp
# check-all sources: app/framework/FloatingLayout.cpp app/framework/TestDriverEnvironment.cpp
# check-all sources: tools/ui-scripts/start-page-resize.mitcad-ui
# The window resized while the Start page shows (mitcad#6376, GitHub
# mitcad/Mitcad#1890) through the real UI, the shared input script
# tools/ui-scripts/start-page-resize.mitcad-ui (also run by
# tools/ui-windows-start-page-resize-test.ps1), in the Floating and the
# Docked layout: none of the view's controls (the orientation cube's Home,
# Pan and Zoom buttons) comes above the page while the window is resized,
# maximized and restored, and after New Design they show and work.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-start-page-resize-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-test-lib.sh"
trap 'ui_cleanup' EXIT
export MITCAD_START_PAGE=1
export MITCAD_TEST_INPUT=$here/ui-scripts/start-page-resize.mitcad-ui
ui_start_display

for chrome in floating docked; do
  ui_layout_pass "$chrome" || continue
  ui_start_app --ui=qt --no-mcp --chrome="$chrome"
  for _ in $(seq 1 600); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$chrome: the driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; ui_fail "$chrome: the driver failed"; exit 1; }
  ui_expect_log 'TestDriver: Start page on top: ' "$chrome: nothing above the Start page while the window is resized"
  ui_expect_log 'TestDriver: done' "$chrome: the cube's buttons work after New Design"
done
ui_finish 'UI Start page: the window resized'
