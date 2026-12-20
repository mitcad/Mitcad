#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/TestDriver.cpp app/framework/TestDriverModel.cpp tools/cli
# check-all sources: core/model-api/src/drafting_line.rs core/drafting/src/dimension core/drafting/src/dimension.rs core/drafting/src/command core/model-drawing/src/annotate_drafting.rs core/model/src/document/drawings.rs
# check-all sources: tools/ui-scripts/drafting-dimensions.mitcad-ui tools/ui-scripts/drafting-dimensions.json
# 2D drafting dimensions (mitcad#4745): the shared input script
# tools/ui-scripts/drafting-dimensions.mitcad-ui of
# tools/ui-drafting-dimensions-test.sh in the Qt frontend: Linear on a
# line's ends making a dimension of 100, Dimension Override setting three
# decimals on it.
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" != 3 ]; then
  echo 'usage: ui-macos-drafting-dimensions-test.sh <app> <cli> <output>' >&2
  exit 2
fi
ui_init "$1" "$3"
cli=$2
UI_TIMEOUT=180
export MITCAD_TEST_WORK=$UI_OUT/files
mkdir -p "$MITCAD_TEST_WORK"
"$cli" run "$here/ui-scripts/drafting-dimensions.json" --save "$MITCAD_TEST_WORK/drafting.mitcad" || exit 1
MITCAD_TEST_INPUT=$here/ui-scripts/drafting-dimensions.mitcad-ui MITCAD_TEST_STEP_MS=100 \
  ui_run_app drafting-dimensions --ui=qt --no-recovery --no-mcp --open "$MITCAD_TEST_WORK/drafting.mitcad"
ui_expect_log '"command":"dim_linear"' 'Linear started by its alias'
ui_expect_log '"undo":"Linear in the paper space of Sheet1 of Drawing1"' 'the dimension made as one undo step'
ui_expect_log '^TestDriver: done' 'the sheet took the dimension'
ui_expect_no_log 'TestDriver: FAIL' 'no failed dimension assertion'
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt drafting dimensions'
