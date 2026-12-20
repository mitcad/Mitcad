#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/TestDriver.cpp tools/cli
# check-all sources: tools/ui-scripts/drawing-missing-balloons.mitcad-ui tools/ui-scripts/drawing-missing-balloons.json
# A Bill of Materials' missing balloons (mitcad#3646): the shared input
# script tools/ui-scripts/drawing-missing-balloons.mitcad-ui of
# tools/ui-drawing-missing-balloons-test.sh in the Qt frontend, in the
# Floating and the Docked layout: the list's Add Missing Balloons puts one
# balloon on the row without one in one undo step, none a second time.
# Usage: tools/ui-macos-drawing-missing-balloons-test.sh <app> <cli> <output>
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" != 3 ]; then
  echo 'usage: ui-macos-drawing-missing-balloons-test.sh <app> <cli> <output>' >&2
  exit 2
fi
ui_init "$1" "$3"
cli=$2
UI_TIMEOUT=180
export MITCAD_TEST_WORK=$UI_OUT/files
mkdir -p "$MITCAD_TEST_WORK"
"$cli" run "$here/ui-scripts/drawing-missing-balloons.json" --save "$MITCAD_TEST_WORK/balloons.mitcad" || exit 1
for layout in floating docked; do
  cp "$MITCAD_TEST_WORK/balloons.mitcad" "$MITCAD_TEST_WORK/balloons-$layout.mitcad"
  MITCAD_TEST_INPUT=$here/ui-scripts/drawing-missing-balloons.mitcad-ui MITCAD_TEST_STEP_MS=100 \
    ui_run_app "drawing-missing-balloons-$layout" --ui=qt --no-recovery --no-mcp "--chrome=$layout" \
    --open "$MITCAD_TEST_WORK/balloons-$layout.mitcad"
  ui_expect_log '^Context menu: Save Format to Template [|] Apply Template Format [(]disabled[)] [|] Add Missing Balloons [|] Hide [|] Delete' "the list's menu ($layout)"
  ui_expect_log '^Drawing missing balloons of 1: added 4; unfilled none' "one balloon for the row without one ($layout)"
  ui_expect_log '^Drawing missing balloons of 1: added none; unfilled none' "none a second time ($layout)"
  ui_expect_log '^TestDriver: done' "the script ran to its end ($layout)"
  ui_expect_no_log 'TestDriver: FAIL' "no failed missing balloons assertion ($layout)"
done
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt Bill of Materials adds its missing balloons'
