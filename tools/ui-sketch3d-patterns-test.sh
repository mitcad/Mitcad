#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/Sketch3dPatternCommands.cpp app/commands/Commands.hpp
# check-all sources: app/MainWindowSketch3d.cpp app/MainWindow.cpp app/sketch/Sketch3dModel.cpp
# check-all sources: app/sketch/Sketch3dModel.hpp app/sketch/Sketch3dController.cpp app/framework/CommandSession.cpp
# check-all sources: tools/ui-scripts/sketch3d-patterns.mitcad-ui tools/ui-scripts/sketch3d-patterns.json
# check-all sources: tools/cli core/sketch core/solver core/model-api
# Mirror, Rectangular Pattern and Circular Pattern in a 3D sketch and Edit
# Pattern on one of them (mitcad#5038, the panels of mitcad#4707) through
# the real UI: the input script tools/ui-scripts/sketch3d-patterns.mitcad-ui
# on a design that mitcad-cli makes (tools/ui-scripts/sketch3d-patterns.json):
# a 3D sketch with a point, a line, an arc and a spline at different
# heights, and a construction plane and three construction axes before it.
# Each command starts from the SKETCH tab's Create menu, Patterns, on the
# geometry selected in the view; the plane, the directions and the axis are
# picked in the view. For each: the preview before OK, Esc leaving the
# sketch as it was, the copies after OK and one undo step. Edit Pattern from
# a copy's context menu shows the stored inputs, previews a new quantity,
# leaves the pattern as it was on Esc and keeps the change as one undo step
# on OK.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sketch3d-patterns-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-sketch3d-patterns.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=${MITCAD_UI_LOG_DIR:-$work} MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/sketch3d-patterns.mitcad-ui
"$cli" run "$here/ui-scripts/sketch3d-patterns.json" --save "$work/sketch3d-patterns.mitcad" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/sketch3d-patterns.mitcad"
for _ in $(seq 1 1500); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail '3D sketch patterns driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log '^Command Mirror started' 'Mirror opened its 3D panel from the Patterns menu'
ui_expect_log '^Mirrored 4 object[(]s[)] of the 3D sketch$' 'OK kept the mirror'
ui_expect_log 'Undo: Mirror in 3DSketch1' 'the mirror was one undo step'
ui_expect_log '^Circular pattern of 4 object[(]s[)] of the 3D sketch, 3 in all$' 'OK kept the circular pattern'
ui_expect_log 'Undo: Circular Pattern in 3DSketch1' 'the circular pattern was one undo step'
ui_expect_log '^Rectangular pattern of 4 object[(]s[)] of the 3D sketch, 4 in all$' 'OK kept the rectangular pattern'
ui_expect_log '^Command Edit Pattern started' 'Edit Pattern opened from the context menu of a copy'
ui_expect_log '^Edited 3D sketch pattern k[0-9]+$' 'OK kept the edited pattern'
ui_expect_log 'Undo: Edit Pattern in 3DSketch1' 'the edit was one undo step'
ui_expect_log 'TestDriver: done' 'the 3D sketch Mirror and pattern panels ran'
ui_finish 'UI 3D sketch Mirror and patterns'
