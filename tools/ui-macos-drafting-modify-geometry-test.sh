#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/TestDriver.cpp app/framework/TestDriverModel.cpp tools/cli
# check-all sources: core/model-api/src/drafting_line.rs core/drafting/src/command core/geom2d/src
# check-all sources: tools/ui-scripts/drafting-modify-geometry.mitcad-ui tools/ui-scripts/drafting-modify-geometry.json
# 2D drafting modify commands on a drawing's sheet (mitcad#4742): the
# shared input script tools/ui-scripts/drafting-modify-geometry.mitcad-ui of
# tools/ui-drafting-modify-geometry-test.sh in the Qt frontend: Offset, Trim and
# Fillet, each object picked by a click on it.
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" != 3 ]; then
  echo 'usage: ui-macos-drafting-modify-geometry-test.sh <app> <cli> <output>' >&2
  exit 2
fi
ui_init "$1" "$3"
cli=$2
UI_TIMEOUT=180
export MITCAD_TEST_WORK=$UI_OUT/files
mkdir -p "$MITCAD_TEST_WORK"
"$cli" run "$here/ui-scripts/drafting-modify-geometry.json" --save "$MITCAD_TEST_WORK/drafting.mitcad" || exit 1
MITCAD_TEST_INPUT=$here/ui-scripts/drafting-modify-geometry.mitcad-ui MITCAD_TEST_STEP_MS=100 \
  ui_run_app drafting-modify-geometry --ui=qt --no-recovery --no-mcp --open "$MITCAD_TEST_WORK/drafting.mitcad"
ui_expect_log 'undo":"Offset in the paper space of Sheet1 of Drawing1' 'Offset copied the clicked line'
ui_expect_log 'undo":"Trim in the paper space of Sheet1 of Drawing1' 'Trim cut the clicked end'
ui_expect_log 'undo":"Fillet in the paper space of Sheet1 of Drawing1' 'Fillet rounded the clicked corner'
ui_expect_log '^TestDriver: done' 'the sheet took the picked objects'
ui_expect_no_log 'TestDriver: FAIL' 'no failed modify assertion'
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt drafting modify'
