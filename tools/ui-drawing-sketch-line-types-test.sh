#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/sketch/SketchController.cpp app/sketch/SketchView.hpp
# check-all sources: app/framework/Ribbon.cpp app/framework/CommandLayout.cpp app/resources/layout/default.json tools/cli
# check-all sources: core/model-api/src/drawing_sketches.rs core/model/src/drawing/view_sketch_def.rs
# check-all sources: tools/ui-scripts/drawing-sketch-line-types.mitcad-ui tools/ui-scripts/drawing-sketch-line-types.json
# The drawing's own sketch tools while a drawing sketch is open in the
# Design sketch editor (mitcad#6816) through the real UI, the input script
# tools/ui-scripts/drawing-sketch-line-types.mitcad-ui on the design that
# mitcad-cli makes (tools/ui-scripts/drawing-sketch-line-types.json: a
# plate, its top view at 2:1 with Sketch1, a rectangle and a projected
# edge): Sketch1 opened from the Drawings card, a line's and the projected
# edge's pattern changed by Line Type, a line hidden, the area it closes
# hatched, the hatch deleted, each read back from the `drawing_sketch`
# query; the sheet given back to the editor; Finish Sketch one undo step,
# and Cancel Sketch. The four tools are chosen in the Sketch tab's Modify
# menu, which has them only for a sketch on a sheet (mitcad#6869).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-drawing-sketch-line-types-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-drawing-sketch-line-types.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
"$cli" run "$here/ui-scripts/drawing-sketch-line-types.json" --save "$work/line-types.mitcad" || exit 1
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/drawing-sketch-line-types.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/line-types.mitcad"
for _ in $(seq 1 450); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'drawing sketch line types driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Drawing sketch editor: opened Sketch1' 'the sketch opened in the Design sketch editor'
ui_expect_log 'Ribbon group SKETCH/MODIFY while sheet_sketch: drawing.sketch_line_type' 'the four tools on the Sketch tab'
ui_expect_log '"op":"pen"' 'a line'"'"'s pattern changed by Line Type'
ui_expect_log '"op":"hide"' 'a line hidden'
ui_expect_log '"op":"hatch"' 'an area hatched'
ui_expect_log '"op":"delete"' 'the hatch deleted'
ui_expect_log '"label":"Edit Sketch1"' 'Finish Sketch made the edits one undo step'
ui_expect_log 'Drawing sketch cancelled: Sketch1' 'Cancel Sketch took the edit back'
ui_expect_log 'TestDriver: done' 'the sheet took the edits'
ui_finish 'UI drawing sketch line types'
