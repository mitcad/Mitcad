#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/OcctViewer.cpp app/OcctViewer.hpp app/OcctViewerCubePlace.cpp
# check-all sources: app/view/CubePlace.cpp app/view/CubePlace.hpp app/view/ViewCube.cpp
# check-all sources: app/framework/FloatingLayout.cpp app/framework/FloatingLayout.hpp app/framework/CubeNest.hpp
# check-all sources: app/view/ViewController.cpp app/framework/TestDriverWidgets.cpp app/MainWindow.cpp tools/cli
# check-all sources: tools/ui-scripts/cube-place.mitcad-ui tools/ui-scripts/cube-place-docked.mitcad-ui
# check-all sources: tools/ui-scripts/invert-selection.json
# check-all sources: tools/ui-scripts/cube-place-keys.mitcad-ui tools/ui-scripts/cube-place-keys.json
# check-all sources: app/sketch/SketchBlocks.cpp
# The orientation cube moved anywhere in the 3D view (mitcad#3347, GitHub
# mitcad/Mitcad#1117) through the real UI, on two blocks that mitcad-cli
# makes (tools/ui-scripts/invert-selection.json):
#   - Floating (tools/ui-scripts/cube-place.mitcad-ui): the default place
#     as before, the handle's drag to the lower left snapped flush, a drag
#     with Space held, a plain drag on the cube still orbiting and a click
#     on a face still turning to it, a smaller window clamping the place and
#     the larger one giving it back, the Command card pushing the cube off
#     and giving it back, Compact view acting only at the default place,
#     Reset Cube Position from the cube's menu;
#   - MitCad again, Floating, without input: the place kept;
#   - Docked (tools/ui-scripts/cube-place-docked.mitcad-ui): the place
#     kept, the handle's and Space's drags, the lower left snapped flush, a
#     click on a face at the new place, a resize keeping the anchor, a
#     double-click on the handle back to the default;
#   - the keyboard, Floating (tools/ui-scripts/cube-place-keys.mitcad-ui
#     on a sketch with a block, tools/ui-scripts/cube-place-keys.json,
#     mitcad#3453): Tab to the Home button and the handle, the arrow keys,
#     Delete and Backspace on the handle, Esc during a drag, Space with
#     the Home button focused, Space held over the cube during Insert Block.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-cube-place-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
# Work folder in the build tree, read after the run: its pictures are for a person
# to look at.
work=$root/build/ui-cube-place${UI_PASS_SUFFIX-}
mkdir -p "$work"
# Without the design locks of a run stopped while its design was open (mitcad#6030).
ui_clear_design_locks "$work"
trap 'ui_cleanup' EXIT
export MITCAD_TEST_WORK=$work
export MITCAD_LOG_ORIENTATION_CUBE=1
"$cli" run "$here/ui-scripts/invert-selection.json" --save "$work/cube-place.mitcad" || exit 1
ui_start_display

# Floating. In the Docked twin too: its pass checks that the cube is where this
# one left it, at the lower left (mitcad#7779).
export MITCAD_TEST_INPUT=$here/ui-scripts/cube-place.mitcad-ui
ui_start_app --ui=qt --no-mcp --chrome=floating --open "$work/cube-place.mitcad"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'cube place driver timed out (Floating)'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Orientation cube place: top-right 0,0; shown at ' 'the default place as before'
ui_expect_log 'Orientation cube moved to bottom-left 0 0' 'the handle snapped the cube into the lower left'
ui_expect_log 'Orientation cube move started by Space' 'Space held moved the cube'
ui_expect_log 'Orientation cube place reset' 'Reset Cube Position'
ui_expect_log 'TestDriver: done' 'the cube moved, kept clear of the cards and reset (Floating)'

# Not in the Docked twin, whose pass uses nothing these steps leave (mitcad#7779).
if ui_layout_pass floating; then
  # MitCad again, without input: the place kept.
  unset MITCAD_TEST_INPUT
  ui_start_app --ui=qt --no-mcp --chrome=floating --open "$work/cube-place.mitcad"
  UI_MARK=0
  ui_expect_new 'Orientation cube place: bottom-left 0,0; shown at ' 'after a restart the cube at the lower left'
  ui_stop_app
fi

# Docked.
export MITCAD_TEST_INPUT=$here/ui-scripts/cube-place-docked.mitcad-ui
if ui_layout_part docked; then
  ui_start_app --ui=qt --no-mcp --chrome=docked --open "$work/cube-place.mitcad"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'cube place driver timed out (Docked)'; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  ui_expect_log 'Orientation cube moved to top-left 0 60' 'Docked: the handle moved the cube'
  ui_expect_log 'Orientation cube place reset' 'Docked: a double-click on the handle reset the place'
  ui_expect_log 'TestDriver: done' 'the cube moved and reset (Docked)'
fi

# Not in the Docked twin, whose pass uses nothing these steps leave (mitcad#7779).
if ui_layout_pass floating; then
  # The keyboard and the keys around the move (mitcad#3453), Floating, on a
  # sketch with a block.
  "$cli" run "$here/ui-scripts/cube-place-keys.json" --save "$work/cube-place-keys.mitcad" || exit 1
  export MITCAD_TEST_INPUT=$here/ui-scripts/cube-place-keys.mitcad-ui
  ui_start_app --ui=qt --no-mcp --chrome=floating --open "$work/cube-place-keys.mitcad"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'cube place driver timed out (keys)'; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  ui_expect_log 'Orientation cube handle has the keyboard' 'Tab reached the handle'
  ui_expect_log 'Orientation cube moved by the keyboard to top-right 356 40' 'an arrow key moved the cube'
  ui_expect_log 'Orientation cube move cancelled' 'Esc during a drag put the cube back'
  ui_expect_log 'Insert Block turned to 90°' 'with the tool field focused Space turned the block, not the cube'
  ui_expect_log 'TestDriver: done' 'the cube from the keyboard, Esc and Space beside other controls'
fi
ui_finish 'UI cube place'
