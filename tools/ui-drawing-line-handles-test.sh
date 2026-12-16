#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/TestDriver.cpp tools/cli
# check-all sources: core/model-api/src/drawing_annotations.rs core/model-api/src/drawing_view_sketch.rs
# check-all sources: core/model/src/drawing/annotate_def.rs core/model-drawing/src/annotate.rs
# check-all sources: tools/ui-scripts/drawing-line-handles.mitcad-ui tools/ui-scripts/drawing-line-handles.json
# Line in a drawing's view (mitcad#5003) through the real UI, the input
# script tools/ui-scripts/drawing-line-handles.mitcad-ui on a design that
# mitcad-cli makes (tools/ui-scripts/drawing-line-handles.json: a plate
# with a sloped edge and a hole, its top view and its front view): Line's
# second end turns along a hovered straight edge and onto 90 degrees; a
# line started on the hole's axis keeps that point and follows the hole; a
# selected line is marked along itself with handles on its ends, one
# dragged lengthens it (its other end's reference kept) and Undo gives it
# back; the Dimension tool picks the line's end and measures from it.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-drawing-line-handles-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-drawing-line-handles.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/drawing-line-handles.mitcad-ui
"$cli" run "$here/ui-scripts/drawing-line-handles.json" --save "$work/plate.mitcad" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/plate.mitcad"
for _ in $(seq 1 600); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'line handles driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Drawing line direction from an edge: ' 'the hovered edge lent its direction'
ui_expect_log '(at 90 degrees)' 'the second end turned upright'
ui_expect_log 'Drawing annotation 2 marked along its path, handles at ' 'the line marked along itself'
ui_expect_log 'Drawing annotation 2 end 1 dragged to ' 'its end handle dragged'
ui_expect_log 'Drawing hover words: End of Line in View' "the line's end under the pointer"
ui_expect_log 'TestDriver: done' 'Line turned, kept its axis point, was lengthened and dimensioned'
ui_finish 'UI drawing Line handles, angles and axis ends'
