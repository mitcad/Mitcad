#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/sketch app/framework/Selection.hpp app/commands/SketchCommands.cpp
# check-all sources: core/model-api/src/drawing_sketch_editor.rs core/model-api/src/drawing_sketches.rs core/model-api/src/drafting_viewport_curve.rs
# check-all sources: core/model/src/drawing/view_drafting_def.rs core/model/src/drawing/view_sketch_def.rs core/drafting/src/drafted_curves.rs
# check-all sources: core/model/src/drawing/model_space_look.rs core/drafting/src/turn.rs core/model-api/src/drafting_view.rs core/model-api/src/drafting_viewports.rs
# check-all sources: tools/ui-scripts/drawing-sketch-model-space.mitcad-ui tools/ui-scripts/drawing-sketch-model-space.json
# A drawing sketch on a model space view (mitcad#6831) through the real UI,
# the input script tools/ui-scripts/drawing-sketch-model-space.mitcad-ui on
# the design that mitcad-cli makes
# (tools/ui-scripts/drawing-sketch-model-space.json: a view at 1:1 of a
# drafted line, a circle and a block reference, with the empty Sketch1):
# Project takes the drafted line and the circle; Line snaps to the drafted
# line's end and Perpendicular holds it to the line; both follow the drafted
# line moved in the model space; Drawing Sketch projects all the view shows;
# the view turned to the left draws its drafting and its frame turned, and a
# drag inside it moves the model as the pointer goes (mitcad#6837).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-drawing-sketch-model-space-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-drawing-sketch-model-space.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
"$cli" run "$here/ui-scripts/drawing-sketch-model-space.json" --save "$work/model-space.mitcad" || exit 1
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/drawing-sketch-model-space.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/model-space.mitcad"
for _ in $(seq 1 450); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'drawing sketch on a model space view driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Drawing sketch editor command pick: a drafted line' 'a drafted line picked for Project'
ui_expect_log 'Drawing sketch editor command pick: a drafted circle' 'a drafted circle picked for Project'
ui_expect_log 'Added constraint perpendicular' 'a line held to the drafted one'
ui_expect_log 'Drawing sketch editor: opened Sketch2' 'Drawing Sketch on the model space view'
ui_expect_log 'Drawing model space view 1 inside: ' 'the model panned in the turned view'
ui_expect_log 'TestDriver: done' 'the sheet took the commands'
ui_finish 'UI drawing sketch on a model space view'
