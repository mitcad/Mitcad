#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/TestDriver.cpp app/framework/TestDriverModel.cpp tools/cli
# check-all sources: core/model-api/src/drafting_line.rs core/model-api/src/drafting_dim_styles.rs core/drafting/src/dimension core/drafting/src/dimension.rs core/drafting/src/command core/model-drawing/src/annotate_drafting.rs core/model/src/document/drawings.rs
# check-all sources: tools/ui-scripts/drafting-dim-style.mitcad-ui tools/ui-scripts/drafting-dimensions.json
# A dimension style's own variables in 2D drafting (mitcad#5031): the
# shared input script
# tools/ui-scripts/drafting-dim-style.mitcad-ui of
# tools/ui-drafting-dim-style-test.sh in the Qt frontend: Linear on a
# line's ends making a dimension of 100, Dimension Style setting the
# current style's DIMTXT to 5.
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" != 3 ]; then
  echo 'usage: ui-macos-drafting-dim-style-test.sh <app> <cli> <output>' >&2
  exit 2
fi
ui_init "$1" "$3"
cli=$2
UI_TIMEOUT=180
export MITCAD_TEST_WORK=$UI_OUT/files
mkdir -p "$MITCAD_TEST_WORK"
"$cli" run "$here/ui-scripts/drafting-dimensions.json" --save "$MITCAD_TEST_WORK/drafting.mitcad" || exit 1
MITCAD_TEST_INPUT=$here/ui-scripts/drafting-dim-style.mitcad-ui MITCAD_TEST_STEP_MS=100 \
  ui_run_app drafting-dim-style --ui=qt --no-recovery --no-mcp --open "$MITCAD_TEST_WORK/drafting.mitcad"
ui_expect_log '"command":"dim_style"' 'Dimension Style started by its alias'
ui_expect_log '"undo":"Dimension Style in the paper space of Sheet1 of Drawing1"' 'the style changed as one undo step'
ui_expect_log '^TestDriver: done' 'the style took the variable'
ui_expect_no_log 'TestDriver: FAIL' 'no failed dimension style assertion'
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt drafting dimension style'
