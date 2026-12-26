#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/ResultRows.cpp app/framework/TestDriver.cpp app/framework/TestDriverModel.cpp tools/cli
# check-all sources: core/model-api/src/drafting_line.rs core/model-api/src/drafting_purge.rs core/drafting/src/command core/drafting/src/purge.rs core/drafting/src/audit.rs core/drafting/src/overkill.rs core/model/src/drawing core/model-leaves/src/drawing
# check-all sources: tools/ui-scripts/drafting-purge.mitcad-ui tools/ui-scripts/drafting-purge.json
# Purge, Audit and Overkill of 2D drafting (mitcad#4757): the shared input
# script tools/ui-scripts/drafting-purge.mitcad-ui of
# tools/ui-drafting-purge-test.sh in the Qt frontend: an unused layer
# purged, the drawing audited, two overlapping lines combined.
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" != 3 ]; then
  echo 'usage: ui-macos-drafting-purge-test.sh <app> <cli> <output>' >&2
  exit 2
fi
ui_init "$1" "$3"
cli=$2
UI_TIMEOUT=180
export MITCAD_TEST_WORK=$UI_OUT/files
mkdir -p "$MITCAD_TEST_WORK"
"$cli" run "$here/ui-scripts/drafting-purge.json" --save "$MITCAD_TEST_WORK/drafting.mitcad" || exit 1
MITCAD_TEST_INPUT=$here/ui-scripts/drafting-purge.mitcad-ui \
  ui_run_app drafting-purge --ui=qt --no-recovery --no-mcp --open "$MITCAD_TEST_WORK/drafting.mitcad"
ui_expect_log '^Panel Drafting result values: Purged = 1, Layers = 1$' "Purge's report shown over the command line"
ui_expect_log '"undo":"Purge in the paper space of Sheet1 of Drawing1"' 'Purge removed the unused layer as one undo step'
ui_expect_log '^Panel Drafting result values: Defects found = ' "Audit's report shown"
ui_expect_log '^Panel Drafting result values: Entities erased = 1, Duplicates = 0, Overlaps combined = 1$' 'Overkill combined the overlapping lines'
ui_expect_log '^TestDriver: model text entity[.]end = \[400,40\]$' 'the line kept reaches over both'
ui_expect_log '^TestDriver: done' 'purged, audited and overkilled'
ui_expect_no_log 'TestDriver: FAIL' 'no failed purge assertion'
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt drafting purge'
