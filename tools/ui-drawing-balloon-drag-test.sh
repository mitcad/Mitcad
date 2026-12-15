#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings/DrawingSheetView.cpp app/drawings/DrawingSheetView.hpp app/drawings/DrawingWorkspace.cpp
# check-all sources: core/model-api/src/drawing_spacing.rs core/model-api/src/drawing_annotations.rs
# check-all sources: core/model-drawing/src/annotate.rs core/model-drawing/src/grid.rs
# check-all sources: tools/ui-scripts/drawing-balloon-drag.mitcad-ui tools/ui-scripts/drawing-balloon-drag.json
# A balloon dragged around a view crowded with occurrences and leaders
# (mitcad#4620, cloud report 1787) through the real UI, the input script
# tools/ui-scripts/drawing-balloon-drag.mitcad-ui on a design that
# mitcad-cli makes (tools/ui-scripts/drawing-balloon-drag.json: twelve
# occurrences of four blocks in a top view with a Bill of Materials and its
# four balloons): held at several places, the balloon's preview shows its
# number and its leader from its arrow there; the drop draws it as the last
# preview showed it with Snap to Grid off, on and bypassed with Shift, and
# zoomed in; Undo puts it back in one step; Esc with the button held puts
# it back and the release moves nothing.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-drawing-balloon-drag-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-drawing-balloon-drag.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/drawing-balloon-drag.mitcad-ui
"$cli" run "$here/ui-scripts/drawing-balloon-drag.json" --save "$work/balloons.mitcad" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/balloons.mitcad"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'balloon drag driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Drawing balloon 3 drag preview: number ' 'the balloon shown where it is dragged'
ui_expect_log 'Drawing drag canceled (Esc): annotation 3' 'Esc puts the dragged balloon back'
ui_expect_log 'at its snap, leader from its anchor' 'the drag on the grid'
ui_expect_log 'TestDriver: done' 'each drop drawn as its last preview, one Undo step'
ui_finish 'UI drawing balloon drag'
