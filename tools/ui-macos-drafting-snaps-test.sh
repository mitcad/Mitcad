#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/sketch/SnapMarkers.cpp app/framework/TestDriver.cpp app/framework/TestDriverModel.cpp tools/cli
# check-all sources: core/model-api/src/drafting_snap.rs core/model-api/src/drafting_line.rs core/drafting/src/snap core/drafting/src/snap.rs core/drafting/src/command
# check-all sources: tools/ui-scripts/drafting-snaps.mitcad-ui tools/ui-scripts/drafting-snaps.json
# 2D drafting snaps on a drawing's sheet (mitcad#4738): the shared input
# script tools/ui-scripts/drafting-snaps.mitcad-ui of
# tools/ui-drafting-snaps-test.sh in the Qt frontend: Line's end snapped
# to an intersection, a point tracked from two acquired ends, END for the
# next click only.
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" != 3 ]; then
  echo 'usage: ui-macos-drafting-snaps-test.sh <app> <cli> <output>' >&2
  exit 2
fi
ui_init "$1" "$3"
cli=$2
UI_TIMEOUT=180
export MITCAD_TEST_WORK=$UI_OUT/files
mkdir -p "$MITCAD_TEST_WORK"
"$cli" run "$here/ui-scripts/drafting-snaps.json" --save "$MITCAD_TEST_WORK/drafting.mitcad" || exit 1
MITCAD_TEST_INPUT=$here/ui-scripts/drafting-snaps.mitcad-ui MITCAD_TEST_STEP_MS=100 \
  ui_run_app drafting-snaps --ui=qt --no-recovery --no-mcp --open "$MITCAD_TEST_WORK/drafting.mitcad"
ui_expect_log '^Drafting snap click: intersection at 70,100( \([0-9]+ acquired\))?$' "Line's end snapped to the intersection"
ui_expect_log '^Drafting snap click: tracking at 300,50 \(2 acquired\)$' 'the point tracked from two acquired ends'
ui_expect_log '^Drafting snap click: free at ' 'END snapped the next click to an end only'
ui_expect_log '^Drafting snap click: intersection at 100,100( \([0-9]+ acquired\))?$' 'the click after END snapped to the running snaps again'
ui_expect_log '^Drafting snap toggles: Snaps off, Ortho on, Polar on, Tracking off$' 'F3, F8 and F11 turned the snaps, ortho and tracking'
ui_expect_log '^Drafting snap toggle button: object_snaps on$' 'the Snaps button turned the snaps on again'
ui_expect_log '^TestDriver: done' 'the sheet took the snapped points'
ui_expect_no_log 'TestDriver: FAIL' 'no failed snap assertion'
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt drafting snaps'
