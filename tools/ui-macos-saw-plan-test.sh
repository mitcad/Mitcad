#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/saw/SawTools.cpp app/saw/ConvertSolidsDialog.cpp app/saw/SawPlanDialog.cpp app/saw/SawSavingsDialog.cpp app/drawings/SawPlanPanel.cpp app/MainWindowMake.cpp core/model/src/document/sheet_parts.rs core/model-api/src/plates.rs core/model-api/src/cut_sheets/saw.rs core/model-drawing/src/straight_cuts.rs core/model-drawing/src/saw_pages.rs app/framework/TestDriver.cpp tools/cli
# check-all sources: tools/ui-scripts/saw-plan.mitcad-ui tools/ui-scripts/saw-plan.json
# Saw plans (app/command-notes/saw-plan.md): the shared input script
# tools/ui-scripts/saw-plan.mitcad-ui of tools/ui-saw-plan-test.sh.
# The plates among a design's solids are made sheet parts, laid out for
# straight cuts, laid out again after a change, their savings searched and
# the pages written as a PDF.
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" != 3 ]; then
  echo 'usage: ui-macos-saw-plan-test.sh <app> <cli> <output>' >&2
  exit 2
fi
ui_init "$1" "$3"
cli=$2
UI_TIMEOUT=300
export MITCAD_TEST_WORK=$UI_OUT/files
mkdir -p "$MITCAD_TEST_WORK"
"$cli" run "$here/ui-scripts/saw-plan.json" --save "$MITCAD_TEST_WORK/saw-plan.mitcad" || exit 1
MITCAD_TEST_INPUT=$here/ui-scripts/saw-plan.mitcad-ui \
  ui_run_app saw-plan --ui=qt --no-recovery --no-mcp --open "$MITCAD_TEST_WORK/saw-plan.mitcad"
ui_expect_log 'Converted solids to sheet parts: 2, 0 failed' 'the plates were converted'
ui_expect_log 'Saw plan savings: 810: 1, 811: 1, 812: 2' 'the savings were searched'
ui_expect_log '^TestDriver: done' 'Saw plans: every step of the script'
ui_expect_no_log 'TestDriver: FAIL' 'no failed step'
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt Saw plans'
