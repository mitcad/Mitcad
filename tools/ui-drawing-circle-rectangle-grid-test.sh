#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/TestDriver.cpp tools/cli
# check-all sources: core/model-api/src/drawing_annotations.rs core/model/src/drawing/annotate_def.rs
# check-all sources: core/model/src/drawing/sheet_copy.rs core/model-drawing/src/annotate.rs
# check-all sources: tools/ui-scripts/drawing-circle-rectangle-grid.mitcad-ui tools/ui-scripts/drawing-view-sketch.json
# Circle and Rectangle with Snap to Grid, a drawn rectangle edited as one
# and a drawn circle's grips (mitcad#5357, GitHub mitcad/Mitcad#1722),
# through the real UI, the input script
# tools/ui-scripts/drawing-circle-rectangle-grid.mitcad-ui on a design that
# mitcad-cli makes (tools/ui-scripts/drawing-view-sketch.json: a plate with
# two holes in Drawing1's top view): Circle's clicks land on the view's
# grid, with Shift where clicked; Rectangle's corners on the sheet's grid;
# a click on a side selects the whole rectangle with corner handles, a
# corner dragged onto the grid resizes it with its sides joined and along
# the sheet, a drag on a side moves it whole, each one undo step; a
# selected circle shows a centre grip and four quadrant grips, a quadrant
# dragged onto the grid sets its radius, its centre moves it; the hover
# over a side of a drawn rectangle, on the sheet or in a view, marks its
# four sides, over a circle the circle alone (mitcad#5496).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-drawing-circle-rectangle-grid-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-drawing-circle-rectangle-grid.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/drawing-circle-rectangle-grid.mitcad-ui
"$cli" run "$here/ui-scripts/drawing-view-sketch.json" --save "$work/plate.mitcad" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/plate.mitcad"
for _ in $(seq 1 600); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'circle and rectangle driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
# The rectangle's sides by the numbers the sheet logged for them: sheet item
# numbers share their range with the 2D drafting's handles (mitcad#4734,
# mitcad#5618), so they are read, not assumed.
side() {
  sed -n "s/^Drawing line \([0-9]*\) from $1 to $2\$/\1/p" "$UI_LOG" | head -1
}
r1=$(side 40.00,40.00 80.00,40.00)
r2=$(side 80.00,40.00 80.00,70.00)
r3=$(side 80.00,70.00 40.00,70.00)
r4=$(side 40.00,70.00 40.00,40.00)
ui_expect_log "Drawing rectangle $r1 selected, corner handles at " 'the rectangle selected as one'
ui_expect_log "Drawing rectangle $r1 corner 2 dragged to 90.0,80.0" 'its corner dragged onto the grid'
ui_expect_log 'Drawing annotation 1 end 1 dragged to 145.0,160.0' "the circle's quadrant dragged onto the grid"
ui_expect_log "Drawing annotations hovered: $r1, $r2, $r3, $r4" 'the hover over a side marks the whole rectangle'
ui_expect_log 'TestDriver: done' 'Circle and Rectangle snapped, the rectangle edited as one, the circle by its grips'
ui_finish 'UI drawing Circle and Rectangle on the grid and their handles'
