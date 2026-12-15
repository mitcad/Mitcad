#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/TestDriver.cpp tools/cli
# check-all sources: core/model-api/src/drawing_annotations.rs core/model-api/src/drawing_view_sketch.rs
# check-all sources: core/model-drawing/src/annotate.rs core/model-drawing/src/hatching.rs
# check-all sources: tools/ui-scripts/drawing-view-sketch.mitcad-ui tools/ui-scripts/drawing-view-sketch.json
# Line and Arc that follow what they snap to, and Hatch (mitcad#3323),
# through the real UI, the shared input script
# tools/ui-scripts/drawing-view-sketch.mitcad-ui (also run by
# tools/ui-windows-drawing-view-sketch-test.ps1) on a design that
# mitcad-cli makes (tools/ui-scripts/drawing-view-sketch.json: a plate with
# a hole in Drawing1's top view): a Line between two of the plate's corners
# keeps its snaps as references and follows the corner when the plate gets
# longer; Hatch at 135° hatches the plate's outline; a Circle about one
# hole's centre through a second hole's follows the second when the pitch
# changes, as does a Line from its quadrant; a Rectangle on the sheet is
# four lines in one undo step (mitcad#4685); Export PDF writes the sheet.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-drawing-view-sketch-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-drawing-view-sketch.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/drawing-view-sketch.mitcad-ui
"$cli" run "$here/ui-scripts/drawing-view-sketch.json" --save "$work/plate.mitcad" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/plate.mitcad"
for _ in $(seq 1 600); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'Line and Hatch driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Drawing line 1 from 130.00,135.00 to 190.00,165.00' 'the line followed its corner'
ui_expect_log 'Drawing hatch 2: ' 'the hatch was drawn'
ui_expect_log 'Drawing circle 3 about 150.00,150.00, radius 15.00' 'the pitch circle followed the holes'
ui_expect_log 'Drawing line 4 from 165.00,148.00' 'the line followed the quadrant'
ui_expect_log 'Drawing line 8 from ' 'the rectangle was drawn'
[ -s "$work/sheet.pdf" ] || { ui_fail 'the PDF was not written'; exit 1; }
ui_expect_log 'TestDriver: done' 'Line followed its snaps, Hatch hatched, the PDF was written'
ui_finish 'UI drawing Line and Arc references and Hatch'
