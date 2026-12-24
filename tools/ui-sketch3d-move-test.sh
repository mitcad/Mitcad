#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/Sketch3dMoveCommand.cpp app/commands/Commands.hpp
# check-all sources: app/sketch/Sketch3dMove.cpp app/sketch/Sketch3dMove.hpp app/sketch/Sketch3dCommandPicks.cpp
# check-all sources: app/sketch/Sketch3dController.cpp app/sketch/Sketch3dSnaps.cpp app/framework/CommandSession.cpp
# check-all sources: app/MainWindowSketch3d.cpp app/MainWindowSelection.cpp app/MainWindow.cpp
# check-all sources: tools/ui-scripts/sketch3d-move.mitcad-ui tools/ui-scripts/sketch3d-move.json
# check-all sources: tools/cli core/sketch core/solver core/model-api
# Move/Copy in a 3D sketch (mitcad#6144) through the real UI: the input
# script tools/ui-scripts/sketch3d-move.mitcad-ui on a design that
# mitcad-cli makes (tools/ui-scripts/sketch3d-move.json): three connected
# lines and a fixed point in a 3D sketch beside a box. M or the SKETCH
# tab's Modify menu opens the panel on the geometry selected in the view.
# Translate by Z Distance, Rotate about a line of the sketch and about the
# box's edge, Point to Point with Create Copy from a point of the sketch to
# the box's corner: the preview before OK, Esc leaving the sketch as it
# was, OK as one undo step; and a fixed point's move saying what holds it.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sketch3d-move-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
# Overwritten by the next run.
work=$root/build/ui-sketch3d-move
mkdir -p "$work"
ui_clear_design_locks "$work"
trap ui_cleanup EXIT
export MITCAD_TEST_WORK=${MITCAD_UI_LOG_DIR:-$work}
export MITCAD_TEST_INPUT=$here/ui-scripts/sketch3d-move.mitcad-ui
"$cli" run "$here/ui-scripts/sketch3d-move.json" --save "$work/sketch3d-move.mitcad" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/sketch3d-move.mitcad"
for _ in $(seq 1 450); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail '3D sketch Move/Copy driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log '^Command Move/Copy started' 'M and the Modify menu opened the 3D panel'
ui_expect_log '^Moved 3 object[(]s[)] of the 3D sketch$' 'OK kept the move'
ui_expect_log 'Undo: Move in 3DSketch1' 'the move was one undo step'
ui_expect_log '^Copied 3 object[(]s[)] of the 3D sketch$' 'OK kept the copy'
ui_expect_log 'Undo: Copy in 3DSketch1' 'the copy was one undo step'
ui_expect_log 'a fixed point holds the geometry' 'the panel said what held the fixed point'
ui_expect_log 'TestDriver: done' 'the 3D sketch Move/Copy panel ran'
ui_finish 'UI 3D sketch Move/Copy'
