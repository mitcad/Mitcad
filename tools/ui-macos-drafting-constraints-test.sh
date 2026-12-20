#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/TestDriver.cpp app/framework/TestDriverModel.cpp tools/cli
# check-all sources: core/model-api/src/drafting_line.rs core/drafting/src/constraint core/drafting/src/constraint.rs core/drafting/src/command core/model/src/document/drawings.rs core/model-api/src/drafting_constraints.rs
# check-all sources: tools/ui-scripts/drafting-constraints.mitcad-ui tools/ui-scripts/drafting-constraints.json app/sketch/ConstraintSymbolStrokes.hpp core/drafting/src/render core/drafting/src/render.rs core/model-api/src/drafting_view.rs
# 2D drafting constraints (mitcad#4753): the shared input script
# tools/ui-scripts/drafting-constraints.mitcad-ui of
# tools/ui-drafting-constraints-test.sh in the Qt frontend: Horizontal
# leveling a line, an aligned dimensional constraint making it 80 long.
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" != 3 ]; then
  echo 'usage: ui-macos-drafting-constraints-test.sh <app> <cli> <output>' >&2
  exit 2
fi
ui_init "$1" "$3"
cli=$2
UI_TIMEOUT=180
export MITCAD_TEST_WORK=$UI_OUT/files
mkdir -p "$MITCAD_TEST_WORK"
"$cli" run "$here/ui-scripts/drafting-constraints.json" --save "$MITCAD_TEST_WORK/drafting.mitcad" || exit 1
MITCAD_TEST_INPUT=$here/ui-scripts/drafting-constraints.mitcad-ui MITCAD_TEST_STEP_MS=100 \
  ui_run_app drafting-constraints --ui=qt --no-recovery --no-mcp --open "$MITCAD_TEST_WORK/drafting.mitcad"
ui_expect_log '"command":"geometric_constraint"' 'Geometric Constraint started by its alias'
ui_expect_log '"undo":"Dimensional Constraint in the paper space of Sheet1 of Drawing1"' 'the dimensional constraint made as one undo step'
ui_expect_log 'Drafting sheet constraints: symbols: horizontal; dynamic: d1=80' 'the symbol and the value drawn on the sheet'
ui_expect_log 'Drafting sheet constraints: symbols: hidden; dynamic: hidden' 'Constraint Bar and Dynamic Constraint Display hid them'
ui_expect_log '"cmd":"drafting_edit_constraint"' 'the value edited in place'
ui_expect_log '"cmd":"drafting_delete_constraints"' 'the symbol picked and deleted'
ui_expect_log '^TestDriver: done' 'the sheet took the constraints'
ui_expect_no_log 'TestDriver: FAIL' 'no failed constraint assertion'
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt drafting constraints'
