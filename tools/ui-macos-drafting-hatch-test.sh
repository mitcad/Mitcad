#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/TestDriver.cpp app/framework/TestDriverModel.cpp tools/cli
# check-all sources: core/model-api/src/drafting_line.rs core/drafting/src/hatch core/drafting/src/command core/model/src/document/drawings.rs
# check-all sources: tools/ui-scripts/drafting-hatch.mitcad-ui tools/ui-scripts/drafting-hatch.json tools/ui-scripts/drafting-hatch.pat
# 2D drafting hatch by a picked point (mitcad#4746): the shared input
# script tools/ui-scripts/drafting-hatch.mitcad-ui of
# tools/ui-drafting-hatch-test.sh in the Qt frontend: a click outside
# refused, a click between a rectangle and a circle hatching the rectangle
# with the circle as its island, the circle hatched with a pattern of the
# user's own pattern file (tools/ui-scripts/drafting-hatch.pat,
# mitcad#5015).
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" != 3 ]; then
  echo 'usage: ui-macos-drafting-hatch-test.sh <app> <cli> <output>' >&2
  exit 2
fi
ui_init "$1" "$3"
cli=$2
UI_TIMEOUT=180
export MITCAD_TEST_WORK=$UI_OUT/files
mkdir -p "$MITCAD_TEST_WORK"
# The user's own pattern file (mitcad#5015).
export MITCAD_DRAFTING_PATTERNS=$here/ui-scripts/drafting-hatch.pat
"$cli" run "$here/ui-scripts/drafting-hatch.json" --save "$MITCAD_TEST_WORK/drafting.mitcad" || exit 1
MITCAD_TEST_INPUT=$here/ui-scripts/drafting-hatch.mitcad-ui MITCAD_TEST_STEP_MS=100 \
  ui_run_app drafting-hatch --ui=qt --no-recovery --no-mcp --open "$MITCAD_TEST_WORK/drafting.mitcad"
ui_expect_log '"command":"hatch"' 'Hatch started by its alias'
ui_expect_log '"undo":"Hatch in the paper space of Sheet1 of Drawing1"' 'the hatch made as one undo step'
ui_expect_log '^Drafting hatch patterns: TESTGRID$' "the user's pattern file read"
ui_expect_log '^TestDriver: done' 'the sheet took the hatch'
ui_expect_no_log 'TestDriver: FAIL' 'no failed hatch assertion'
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt drafting hatch'
