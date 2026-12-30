#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/view/ViewPanes.cpp app/view/ViewPanes.hpp app/view/ViewPaneCameras.cpp app/view/PaneCamera.hpp
# check-all sources: app/MainWindowViewPanes.cpp app/sketch/Sketch3dPane.hpp app/framework/FloatingLayout.cpp
# check-all sources: app/sketch/Sketch3dController.cpp app/sketch/Sketch3dController.hpp app/sketch/Sketch3dTools.cpp
# check-all sources: app/sketch/Sketch3dEditing.cpp app/sketch/Sketch3dSnaps.cpp app/sketch/Sketch3dCommandPicks.cpp
# check-all sources: app/sketch/Sketch3dMove.cpp app/view/ViewController.cpp app/MainWindowSketch3d.cpp
# check-all sources: app/framework/TestDriver.cpp tools/cli
# check-all sources: tools/ui-scripts/sketch3d-viewports.mitcad-ui tools/ui-scripts/sketch3d-viewports.json
# Multiple Viewports of a 3D sketch (mitcad#7663) through the real UI, in
# the Floating layout and in the Docked one: the input script
# tools/ui-scripts/sketch3d-viewports.mitcad-ui on a design that mitcad-cli
# makes (tools/ui-scripts/sketch3d-viewports.json). The four viewports show
# one sketch: a line to (10, 20, 30) at (10, 20), (10, 30) and (20, 30) in
# Top, Front and Right while it is drawn and after; points, lines and arcs
# drawn in each; an endpoint dragged in each; a line from one viewport to
# another; a constrained point dragged over the divider; Move/Copy picked in
# two of them; a turned sketch frame; each edit one undo step, Undo and Redo
# in all four; a narrow and a wide window; the view before them back at the
# end.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sketch3d-viewports-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
# Left after a run by hand, with its pictures; a check keeps those in its
# log folder.
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-sketch3d-viewports.XXXXXX") || exit 2
trap ui_cleanup EXIT
export MITCAD_TEST_INPUT=$here/ui-scripts/sketch3d-viewports.mitcad-ui
ui_start_display

for layout in floating docked; do
  ui_layout_pass "$layout" || continue
  echo "--- $layout: a 3D sketch in four viewports"
  mkdir -p "$work/$layout"
  export MITCAD_TEST_WORK=${MITCAD_UI_LOG_DIR:-$work/$layout}
  "$cli" run "$here/ui-scripts/sketch3d-viewports.json" --save "$work/$layout/sketch3d-viewports.mitcad" || exit 1
  ui_start_app --ui=qt --no-mcp --chrome="$layout" --open "$work/$layout/sketch3d-viewports.mitcad"
  for _ in $(seq 1 475); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$layout: the driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; ui_fail "$layout: the driver failed"; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'Undo: Drag in 3DSketch1' "$layout: the drag over the divider was one undo step"
  ui_expect_log 'Undo: Move in 3DSketch1' "$layout: the move picked in two viewports was one undo step"
  ui_expect_log 'TestDriver: done' "$layout: the 3D sketch was edited in four viewports"
  cp -f "$UI_LOG" "$work/$layout.log"
done
ui_finish 'UI 3D sketch Multiple Viewports'
