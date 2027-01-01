#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/TestDriver.cpp app/framework/TestDriverSketch.cpp tools/cli
# check-all sources: core/model-api/src/drafting_view.rs core/drafting/src/render.rs core/drafting/src/command core/drafting/src/quick_select
# check-all sources: tools/ui-scripts/drafting-model-tab.mitcad-ui tools/ui-scripts/drafting-model-tab.json
# check-all alone: a frame, a command's answer and a selection query have a limit of 500 ms
# The 2D drafting Model tab and drafting view (mitcad#4737) through the
# real UI, the shared input script tools/ui-scripts/drafting-model-tab.mitcad-ui
# on the design that mitcad-cli makes
# (tools/ui-scripts/drafting-model-tab.json) and a DXF file of 100 000 lines
# written here: the Model tab shows the model space whole, wheel zooms and a
# middle-button pan paint each frame under the test's limit of 500 ms, the
# command line's Zoom (Z, and 'Z during Line) shows a window where the lines
# are drawn where they lie, Line draws in the model space, an edit asks for
# one tile only, and Quick Select of one layer's 20 000 lines answers and is
# shown under the same limit (mitcad#5315).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-drafting-model-tab-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-drafting-model-tab.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
"$cli" run "$here/ui-scripts/drafting-model-tab.json" --save "$work/drafting.mitcad" || exit 1
# 100 000 lines, 8 long, in 250 rows 10 apart of 400 columns 10 apart; row r on
# the layer Grid<r mod 5 + 1>.
awk 'BEGIN {
  printf "0\nSECTION\n2\nHEADER\n9\n$INSUNITS\n70\n4\n0\nENDSEC\n0\nSECTION\n2\nENTITIES\n"
  h = 256
  for (r = 0; r < 250; r++) for (c = 0; c < 400; c++) {
    printf "0\nLINE\n5\n%X\n8\nGrid%d\n10\n%d\n20\n%d\n11\n%d\n21\n%d\n", h++, r % 5 + 1, c * 10, r * 10, c * 10 + 8, r * 10
  }
  printf "0\nENDSEC\n0\nEOF\n"
}' > "$work/plan.dxf"
export MITCAD_DRAFTING_DXF=$work/plan.dxf
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/drafting-model-tab.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/drafting.mitcad"
for _ in $(seq 1 1200); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'drafting Model tab driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Drawing model space shown: D2' 'the Model tab showed the model space'
ui_expect_log ', 100000 entities, pixel ' 'the model space was drawn whole'
ui_expect_log '"view":{"change":"window"' 'Zoom typed showed a window of the model space'
ui_expect_log 'TestDriver: drafting ink model-window.png: ' 'the lines were drawn where they lie'
ui_expect_log '"undo":"Line in the model space of Plan"' 'Line typed drew in the model space'
ui_expect_log 'Quick Select found 20000 entities' "one layer's lines were selected"
ui_expect_log 'TestDriver: done' 'the Model tab panned, zoomed, ran typed commands and repainted one tile'
ui_finish 'UI drafting Model tab'
