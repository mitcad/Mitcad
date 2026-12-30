#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/sketch/Sketch3dCutTool.cpp app/sketch/Sketch3dCut.cpp app/sketch/Sketch3dCut.hpp
# check-all sources: app/sketch/Sketch3dController.cpp app/sketch/Sketch3dController.hpp app/sketch/Sketch3dTools.cpp
# check-all sources: app/sketch/Sketch3dPalette.cpp app/MainWindowSketch3d.cpp app/MainWindow.cpp
# check-all sources: tools/ui-scripts/sketch3d-curve-tools.mitcad-ui tools/ui-scripts/sketch3d-curve-tools.json
# check-all sources: tools/cli core/sketch core/solver core/model-api
# Trim, Extend, Break and Offset in a 3D sketch (mitcad#6979) through the
# real UI: the input script tools/ui-scripts/sketch3d-curve-tools.mitcad-ui
# on a design that mitcad-cli makes (sketch3d-curve-tools.json beside it):
# lines of a 3D sketch beside a box. A click and a drag of Trim, each one
# undo step; a line's end extended to the box's side, picked after it; a line
# broken where another crosses it; a line offset at a typed Distance, and a
# chain in no one plane refused in words.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sketch3d-curve-tools-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
# Work folder in the build tree, read after the run: its pictures are for a person
# to look at.
work=$root/build/ui-sketch3d-curve-tools
mkdir -p "$work"
ui_clear_design_locks "$work"
trap ui_cleanup EXIT
export MITCAD_TEST_WORK=${MITCAD_UI_LOG_DIR:-$work}
export MITCAD_TEST_INPUT=$here/ui-scripts/sketch3d-curve-tools.mitcad-ui
"$cli" run "$here/ui-scripts/sketch3d-curve-tools.json" --save "$work/sketch3d-curve-tools.mitcad" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/sketch3d-curve-tools.mitcad"
for _ in $(seq 1 450); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail '3D sketch curve tools driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'TestDriver: done' 'the 3D sketch curve tools ran'
ui_finish 'UI 3D sketch curve tools'
