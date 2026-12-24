#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/framework/FloatingLayout.cpp app/framework/FloatingLayout.hpp app/framework/CubeNest.hpp
# check-all sources: app/framework/Ribbon.cpp app/framework/Ribbon.hpp app/OcctViewer.cpp app/OcctViewer.hpp
# check-all sources: app/MainWindow.cpp app/framework/TestDriverWidgets.cpp tools/cli
# check-all sources: tools/ui-scripts/cube-corner.mitcad-ui tools/ui-scripts/invert-selection.json
# check-all sources: app/framework/CompactView.cpp app/framework/CompactView.hpp app/view/ViewController.cpp
# check-all sources: app/view/ViewCube.cpp app/view/ViewCube.hpp app/OcctViewerCubePlace.cpp
# The orientation cube's corner in the Floating layout (mitcad#2872, GitHub
# mitcad/Mitcad#916; mitcad#3093) through the real UI, the input script
# tools/ui-scripts/cube-corner.mitcad-ui on two blocks that mitcad-cli makes
# (tools/ui-scripts/invert-selection.json), at 75 %: with Compact view off
# (the default) below the rows, the panel whole, in a wide, a 1280 x 720
# and a narrow window, with the tall selection card and Box's Command card
# below it; with Compact view on (Preferences › Display) nested in the
# panel's upper right corner beside the tabs, the search moved left, in
# the wide and the 1280 x 720 window, below the rows in a narrow window
# whose groups fill the panel; 150 % nested; off again: below at once.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-cube-corner-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
# The design and the screenshots stay in the git-ignored build folder.
work=$root/build/ui-cube-corner
mkdir -p "$work"
# Without the design locks of a run stopped while its design was open (mitcad#6030).
ui_clear_design_locks "$work"
trap 'ui_cleanup' EXIT
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/cube-corner.mitcad-ui
"$cli" run "$here/ui-scripts/invert-selection.json" --save "$work/cube-corner.mitcad" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --chrome=floating --open "$work/cube-corner.mitcad"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'cube corner driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Floating cube corner: below the rows' 'the cube below the rows by default'
ui_expect_log 'Floating compact view on' 'Compact view turned on'
ui_expect_log 'Floating cube corner: in ribbon at' 'the cube nested beside the tabs with Compact view'
ui_expect_log 'TestDriver: cube corner: ' 'the cube corner checked live'
ui_expect_log 'TestDriver: done' 'the orientation cube corner'
ui_finish 'UI cube corner'
