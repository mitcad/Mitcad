#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/view/ViewPanes.cpp app/view/ViewPanes.hpp app/view/ViewPaneCameras.cpp app/view/PaneCamera.hpp
# check-all sources: app/MainWindowViewPanes.cpp app/sketch/Sketch3dPane.hpp app/framework/FloatingLayout.cpp
# check-all sources: app/sketch/Sketch3dController.cpp app/sketch/Sketch3dTools.cpp app/sketch/Sketch3dEditing.cpp
# check-all sources: app/framework/TestDriver.cpp tools/cli
# check-all sources: tools/ui-scripts/sketch3d-viewports.mitcad-ui tools/ui-scripts/sketch3d-viewports.json
# Multiple Viewports of a 3D sketch (mitcad#7663) on macOS, through the test
# driver: the steps of tools/ui-sketch3d-viewports-test.sh
# (tools/ui-scripts/sketch3d-viewports.mitcad-ui) on the design mitcad-cli
# makes (tools/ui-scripts/sketch3d-viewports.json), in the Floating layout
# and in the Docked one. The view moves between the viewports with its
# OpenGL context, which each platform composes in its own way.
# Usage: tools/ui-macos-sketch3d-viewports-test.sh <app> <mitcad-cli> [output directory]
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" -lt 2 ] || [ "$#" -gt 3 ]; then
  echo "usage: $0 <app> <mitcad-cli> [output directory]" >&2
  exit 2
fi
ui_init "$1" "${3:-ui-macos-sketch3d-viewports}"
UI_TIMEOUT=240
for layout in floating docked; do
  mkdir -p "$UI_OUT/files/$layout"
  "$2" run "$here/ui-scripts/sketch3d-viewports.json" --save "$UI_OUT/files/$layout/sketch3d-viewports.mitcad" \
    > "$UI_OUT/setup-$layout.log" 2>&1 || {
    cat "$UI_OUT/setup-$layout.log" >&2
    exit 1
  }
  MITCAD_TEST_WORK=$UI_OUT/files/$layout MITCAD_TEST_INPUT=$here/ui-scripts/sketch3d-viewports.mitcad-ui \
    ui_run_app "sketch3d-viewports-$layout" --ui=qt --chrome="$layout" --no-recovery --no-mcp \
    --open "$UI_OUT/files/$layout/sketch3d-viewports.mitcad"
  ui_expect_log 'Undo: Drag in 3DSketch1' "$layout: the drag over the divider was one undo step"
  ui_expect_log 'Undo: Move in 3DSketch1' "$layout: the move picked in two viewports was one undo step"
  ui_expect_log 'TestDriver: done' "$layout: the 3D sketch was edited in four viewports"
  ui_expect_no_log '^TestDriver: FAIL' "$layout: no failed driver assertion"
done
[ "$UI_FAILURES" = 0 ] || exit 1
