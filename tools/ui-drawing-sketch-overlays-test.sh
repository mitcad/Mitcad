#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/TestDriver.cpp app/framework/TestDriverModel.cpp tools/cli
# check-all sources: core/model-api/src/drawing_sketches.rs core/model-api/src/drawing_sketch_marks.rs core/model/src/drawing/view_sketch_def.rs
# check-all sources: tools/ui-scripts/drawing-sketch-overlays.mitcad-ui tools/ui-scripts/drawing-sketch-overlays.json app/sketch/ConstraintSymbolStrokes.hpp app/sketch/SketchController.cpp
# The editing overlays of an open drawing sketch (mitcad#5832) through the
# real UI, the input script tools/ui-scripts/drawing-sketch-overlays.mitcad-ui
# on the design that mitcad-cli makes
# (tools/ui-scripts/drawing-sketch-overlays.json: a plate, its top view at
# 2:1 with Sketch1, a line held horizontal and 10 mm long and a free line):
# Sketch1 opened from the Drawings card opens in the Design sketch editor
# on the sheet (mitcad#5845), which shows its constraint symbol and its
# value over the sheet; a double-click on the value edits it in place; a
# point dragged moves it; Finish Sketch makes the edits one undo step.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-drawing-sketch-overlays-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-drawing-sketch-overlays.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
"$cli" run "$here/ui-scripts/drawing-sketch-overlays.json" --save "$work/overlays.mitcad" || exit 1
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/drawing-sketch-overlays.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/overlays.mitcad"
for _ in $(seq 1 600); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'drawing sketch overlays driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Drawing sketch opened: Sketch1 in view 1' 'the sketch opened from the Drawings card'
ui_expect_log 'Drawing sketch editor: opened Sketch1' 'the sketch opened in the Design sketch editor'
ui_expect_log '(horizontal by c' 'its symbol drawn over the sheet'
ui_expect_log 'Sketch value editor at ' 'the value edited in place'
ui_expect_log 'Dragged p' 'a point dragged'
ui_expect_log '"label":"Edit Sketch1"' 'Finish Sketch made the edits one undo step'
ui_expect_log 'TestDriver: done' 'the sheet took the edits'
ui_finish 'UI drawing sketch overlays'
