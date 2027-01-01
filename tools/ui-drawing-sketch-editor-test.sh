#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/sketch app/OcctViewer.cpp app/OcctViewer.hpp app/view/OcctViewerSketchView.cpp
# check-all sources: app/MainWindow.cpp app/MainWindowSketchCancel.cpp app/commands/SketchCommands.cpp
# check-all sources: core/model-api/src/drawing_sketch_editor.rs core/model-api/src/drawing_sketches.rs core/model/src/document/sketch_redirect.rs
# check-all sources: tools/ui-scripts/drawing-sketch-editor.mitcad-ui tools/ui-scripts/drawing-sketch-editor.json
# The Design sketch editor on the drawing sheet (mitcad#5845) through the
# real UI, the input script tools/ui-scripts/drawing-sketch-editor.mitcad-ui
# on the design that mitcad-cli makes (tools/ui-scripts/drawing-sketch-editor.json:
# a plate, its top view at 2:1 with the empty Sketch1, turned 30 degrees):
# Sketch1 opened from the Drawings card opens the Design sketch editor with
# the Sketch tab and the Sketch Palette; its Line, Circle and Rectangle draw
# where the sheet is clicked, Horizontal/Vertical and Sketch Dimension
# constrain and dimension the line, a click selects and Delete deletes,
# Finish Sketch makes the edit one undo step and Cancel Sketch takes an
# edit back. Then Delete on the sketch's row (mitcad#8160): from its menu,
# with the key, with its view's row selected too, and with the key after a
# click that opened its drawing.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-drawing-sketch-editor-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-drawing-sketch-editor.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
"$cli" run "$here/ui-scripts/drawing-sketch-editor.json" --save "$work/editor.mitcad" || exit 1
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/drawing-sketch-editor.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/editor.mitcad"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'drawing sketch editor driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Drawing sketch editor: opened Sketch1 (view 1, scale 2, turn 30, ' 'the editor opened on the turned 2:1 view'
ui_expect_log 'Drawing sketch editor: Sketch tab and Sketch Palette shown for Sketch1' 'the Sketch tab and the Sketch Palette'
ui_expect_log 'Sketch tool Line' 'the Sketch tab'"'"'s Line on the sheet'
ui_expect_log 'Sketch tool Center Diameter Circle' 'the Sketch tab'"'"'s Circle on the sheet'
ui_expect_log 'Sketch tool 2-Point Rectangle' 'the Sketch tab'"'"'s Rectangle on the sheet'
ui_expect_log 'Added constraint horizontal' 'a constraint by the constraint tool'
ui_expect_log 'Added dimension k' 'a dimension by Sketch Dimension'
ui_expect_log 'Drawing sketch editor picked c' 'a click selecting a curve'
ui_expect_log '"label":"Edit Sketch1"' 'Finish Sketch as one undo step'
ui_expect_log 'Drawing sketch cancelled: Sketch1' 'Cancel Sketch'
ui_expect_log 'Drawings card menu: Edit Sketch | Hide | Delete' 'Delete in the menu of the sketch'"'"'s row'
ui_expect_log 'Drawings card delete Base View 1, Sketch1' 'the sketch and its view deleted together'
ui_expect_log 'TestDriver: done' 'the sheet took the edits'
ui_finish 'UI drawing sketch editor'
