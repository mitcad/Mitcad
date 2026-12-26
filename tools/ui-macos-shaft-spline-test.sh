#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/ShaftSplineCommands.cpp core/model/src/features/shaft_spline.rs core/model-leaves/src/features/shaft_spline app/framework/TestDriver.cpp tools/cli
# check-all sources: tools/ui-scripts/shaft-spline.mitcad-ui tools/ui-scripts/shaft-spline.json
# Shaft Spline (mitcad#2646): the shared input script tools/ui-scripts/shaft-spline.mitcad-ui of
# tools/ui-shaft-spline-test.sh in the Qt frontend. A shaft's side picked: Teeth filled from its diameter, a close fit, the spline added;
# two hubs' splines edited keep their mates (mitcad#6401).
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" != 3 ]; then
  echo 'usage: ui-macos-shaft-spline-test.sh <app> <cli> <output>' >&2
  exit 2
fi
ui_init "$1" "$3"
cli=$2
UI_TIMEOUT=180
export MITCAD_TEST_WORK=$UI_OUT/files
mkdir -p "$MITCAD_TEST_WORK"
"$cli" run "$here/ui-scripts/shaft-spline.json" --save "$MITCAD_TEST_WORK/shaft-spline.mitcad" || exit 1
MITCAD_TEST_INPUT=$here/ui-scripts/shaft-spline.mitcad-ui \
  ui_run_app shaft-spline --ui=qt --no-recovery --no-mcp --open "$MITCAD_TEST_WORK/shaft-spline.mitcad"
ui_expect_log 'Added shaft spline \(ISO 4156 Involute\)' 'the shaft spline was added'
ui_expect_log '^TestDriver: done' 'Shaft Spline (mitcad#2646): every step of the script'
ui_expect_no_log 'TestDriver: FAIL' 'no failed step'
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt Shaft Spline (mitcad#2646)'
