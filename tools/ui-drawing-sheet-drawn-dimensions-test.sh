#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/TestDriver.cpp tools/cli
# check-all sources: core/model-api/src/drawing_annotations.rs core/model-api/src/drawing_annotations
# check-all sources: core/model-api/src/drawing_spacing.rs core/model/src/drawing core/model-leaves/src/drawing core/model-drawing/src/annotate.rs
# check-all sources: tools/ui-scripts/drawing-sheet-drawn-dimensions.mitcad-ui tools/ui-scripts/drawing-sheet-drawn-dimensions.json
# Snaps and picks on geometry drawn on the sheet (mitcad#5553) through the
# real UI, the shared input script
# tools/ui-scripts/drawing-sheet-drawn-dimensions.mitcad-ui (also run by
# tools/ui-windows-drawing-sheet-drawn-dimensions-test.ps1 and
# tools/ui-macos-drawing-sheet-drawn-dimensions-test.sh) on a design that
# mitcad-cli makes (tools/ui-scripts/drawing-sheet-drawn-dimensions.json:
# an empty A3 drawing): a rectangle and a circle drawn on the sheet; a
# line snapped to the rectangle's corner and the circle's quadrant;
# Dimension takes a side by a click on its middle, another side by its two
# corners and the circle's diameter by a click on its rim; the
# rectangle's corner dragged, the dimensions follow; Undo. Then
# (mitcad#5682) a note's leader and a balloon to the rectangle's corners,
# and a text placed on a corner by its snap.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-drawing-sheet-drawn-dimensions-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-drawing-sheet-drawn-dimensions.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/drawing-sheet-drawn-dimensions.mitcad-ui
"$cli" run "$here/ui-scripts/drawing-sheet-drawn-dimensions.json" --save "$work/sheet.mitcad" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/sheet.mitcad"
for _ in $(seq 1 1200); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'sheet drawn dimensions driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Drawing point snapped to end on the sheet at 80.00,70.00' 'the line snapped to the corner'
ui_expect_log 'Drawing point snapped to quadrant on the sheet at 150.00,110.00' 'the line snapped to the quadrant'
ui_expect_log 'Drawing hover words: Line on Sheet' 'the side named before the click'
ui_expect_log 'Drawing pick on the sheet: circle {"item":' 'the circle picked by its rim'
ui_expect_log 'Drawing rectangle 1 corner 2 dragged to 100.0,90.0' 'the corner dragged'
ui_expect_log '"type":"note"' 'a note on the corner'
ui_expect_log ': number 1 at ' 'a balloon on the corner'
ui_expect_log 'Drawing place snapped to end on the sheet at 40.00,40.00' 'the text on the corner'
ui_expect_log 'TestDriver: done' 'the drawn geometry dimensioned and followed'
ui_finish 'UI drawing sheet drawn dimensions'
