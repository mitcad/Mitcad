#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/TestDriver.cpp tools/cli
# check-all sources: core/model-api/src/drawing_annotations.rs core/model-drawing/src/annotate.rs
# check-all sources: tools/ui-scripts/drawing-reattach.mitcad-ui tools/ui-scripts/drawing-reattach.json
# Re-attach for every annotation on a view (mitcad#4574) through the real
# UI, the input script tools/ui-scripts/drawing-reattach.mitcad-ui on a
# design that mitcad-cli makes (tools/ui-scripts/drawing-reattach.json:
# three blocks in a front view with two Linear Dimensions, a note and a
# weld symbol): a healthy dimension's second pick re-attached from its
# panel (Enter keeps the first; a click on nothing asks again), its
# tolerance and text kept, one undo step; a note and a weld symbol
# re-attached from their right-click menus, their texts and welds kept;
# Esc halfway changes nothing; a dimension broken by a cut of the design
# itself re-attached from its panel, the pick its view lost asked first.
# Since mitcad#5246 (a top view added): the hover during Re-attach
# answers an edge, a circle, an arc and a corner as the Dimension tool's;
# a Linear Dimension re-attached with Type Auto to a hole alone becomes
# its diameter, one Undo bringing the linear one back, and to a single
# edge its length; a dimension and a note re-attached to geometry on the
# top view move to it.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-drawing-reattach-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-drawing-reattach.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/drawing-reattach.mitcad-ui
"$cli" run "$here/ui-scripts/drawing-reattach.json" --save "$work/blocks.mitcad" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/blocks.mitcad"
for _ in $(seq 1 1200); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 're-attach driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Drawing Re-attach keeps pick 1 of annotation 1' 'Enter keeps a pick'
ui_expect_log 'Drawing Re-attach: nothing for pick 2 of annotation 1 there' 'a click on nothing asks again'
ui_expect_log 'Drawing Re-attach asks pick 2 of 2 of annotation 4: not shown' 'the lost pick of a broken dimension asked first'
ui_expect_log 'Drawing hover: point at ' 'the hover during Re-attach answers a corner'
ui_expect_log 'Drawing Re-attach: annotation 1 dimensions its first pick alone' 'Auto dimensions a pick alone'
ui_expect_log 'Drawing Re-attach: annotation 4 moves to view 2' 'a dimension moves to another view'
ui_expect_log 'Drawing Re-attach: annotation 2 moves to view 2' 'a note moves to another view'
ui_expect_log 'TestDriver: done' 'annotations re-attached from the panel and the menu, Esc and a broken one'
ui_finish 'UI drawing re-attach'
