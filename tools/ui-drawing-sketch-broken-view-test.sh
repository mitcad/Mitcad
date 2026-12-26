#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/sketch app/OcctViewer.cpp app/OcctViewer.hpp app/view/OcctViewerSketchView.cpp
# check-all sources: app/MainWindow.cpp app/commands/SketchCommands.cpp
# check-all sources: core/model-api/src/drawing_sketch_editor.rs core/model-api/src/drawing_sketches.rs core/model-api/src/drawing_sketch_breaks.rs
# check-all sources: core/model-api/src/drawing_sketch_marks.rs core/model-drawing/src/clip.rs
# check-all sources: tools/ui-scripts/drawing-sketch-broken-view.mitcad-ui tools/ui-scripts/drawing-sketch-broken-view.json
# The Design sketch editor on a broken view (mitcad#6318) through the real
# UI, the input script tools/ui-scripts/drawing-sketch-broken-view.mitcad-ui
# on the design that mitcad-cli makes
# (tools/ui-scripts/drawing-sketch-broken-view.json: a plate, its top view
# at 2:1 with a break and Sketch1 with a line across it): a line drawn
# beyond the break has its true coordinates in the model and is selected
# where the sheet draws it; the gap gives no point and picks nothing.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-drawing-sketch-broken-view-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-drawing-sketch-broken-view.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
"$cli" run "$here/ui-scripts/drawing-sketch-broken-view.json" --save "$work/broken.mitcad" || exit 1
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/drawing-sketch-broken-view.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/broken.mitcad"
for _ in $(seq 1 450); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'drawing sketch broken view driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log ', broken x 20.000 to 80.000 (gap 20)' 'the editor with the view'"'"'s break'
ui_expect_log 'Sketch tool Line' 'Line on the broken view'
ui_expect_log 'Drawing sketch editor picked c' 'a curve selected where the sheet draws it'
ui_expect_log 'Drawing sketch editor picked nothing' 'no curve in the gap'
ui_expect_log 'TestDriver: done' 'the sheet took the edits'
ui_finish 'UI drawing sketch broken view'
