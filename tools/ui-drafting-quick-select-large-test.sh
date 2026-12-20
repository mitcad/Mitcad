#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/TestDriver.cpp app/framework/TestDriverSketch.cpp tools/cli
# check-all sources: core/model-api/src/drafting_select.rs core/drafting/src/quick_select.rs core/drafting/src/quick_select core/drafting/src/command/select_cmds.rs core/drafting/src/select.rs
# check-all sources: tools/ui-scripts/drafting-quick-select-large.mitcad-ui tools/ui-scripts/drafting-quick-select-large.json
# 2D drafting Quick Select and Select Similar on a large model space
# (mitcad#5315) through the real UI, the shared input script
# tools/ui-scripts/drafting-quick-select-large.mitcad-ui (also run by
# tools/ui-windows-drafting-quick-select-large-test.ps1 and
# tools/ui-macos-drafting-quick-select-large-test.sh) on the design that
# mitcad-cli makes (tools/ui-scripts/drafting-quick-select-large.json) and
# a DXF file of 100 000 lines on five layers written here: Quick Select of
# the lines on one layer and Select Similar from one line each select
# 20 000 lines, the command line's answer and the selection's highlight
# each under the test's frame limit of 500 ms.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-drafting-quick-select-large-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-drafting-quick-select-large.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
"$cli" run "$here/ui-scripts/drafting-quick-select-large.json" --save "$work/drafting.mitcad" || exit 1
# 100 000 lines, 8 long, in 250 rows 10 apart of 400 columns 10 apart;
# row r on the layer Grid<r mod 5 + 1>.
awk 'BEGIN {
  printf "0\nSECTION\n2\nHEADER\n9\n$INSUNITS\n70\n4\n0\nENDSEC\n0\nSECTION\n2\nENTITIES\n"
  h = 256
  for (r = 0; r < 250; r++) for (c = 0; c < 400; c++) {
    printf "0\nLINE\n5\n%X\n8\nGrid%d\n10\n%d\n20\n%d\n11\n%d\n21\n%d\n", h++, r % 5 + 1, c * 10, r * 10, c * 10 + 8, r * 10
  }
  printf "0\nENDSEC\n0\nEOF\n"
}' > "$work/plan.dxf"
export MITCAD_DRAFTING_DXF=$work/plan.dxf
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/drafting-quick-select-large.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/drafting.mitcad"
for _ in $(seq 1 1200); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'drafting large Quick Select driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Drawing model space shown: D2' 'the Model tab showed the model space'
ui_expect_log ', 100000 entities, pixel ' 'the model space of 100 000 lines was drawn'
ui_expect_log 'Quick Select found 20000 entities' 'the lines on one layer selected'
ui_expect_log 'Select Similar found 20000 entities' 'the lines like one line selected'
ui_expect_log ' ms, 20000 selected' 'the selection was shown'
ui_expect_log 'TestDriver: done' 'each answer and highlight within the frame limit'
ui_finish 'UI drafting Quick Select and Select Similar on 100 000 lines'
