#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/SweepCommands.cpp app/commands/SurfaceCommands.cpp app/commands/LoftEdit.cpp
# check-all sources: app/commands/LoftEnds.cpp app/MainWindow.cpp app/framework/CommandRegistry.cpp
# check-all sources: app/browser/TimelineHistoryList.cpp core/model/src/features/loft.rs tools/cli
# check-all sources: tools/ui-scripts/loft-edit-inputs.mitcad-ui tools/ui-scripts/loft-edit-inputs.json
# Saved lofts edited in their panels (mitcad#4625, mitcad#4669, GitHub
# mitcad/Mitcad#1608): the shared input script
# tools/ui-scripts/loft-edit-inputs.mitcad-ui of
# tools/ui-loft-edit-inputs-test.sh in the Qt frontend. A loft of four
# profiles along a Centerline of three curves, a loft whose rails are
# chained differently and a surface loft along a Centerline keep their
# inputs through OK; a loft with a rail of fixed geometry names it in the
# notice; from the timeline's strip and from the History list's rows.
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" != 3 ]; then
  echo 'usage: ui-macos-loft-edit-inputs-test.sh <app> <cli> <output>' >&2
  exit 2
fi
ui_init "$1" "$3"
cli=$2
UI_TIMEOUT=330
export MITCAD_TEST_WORK=$UI_OUT/files
mkdir -p "$MITCAD_TEST_WORK"
"$cli" run "$here/ui-scripts/loft-edit-inputs.json" --save "$MITCAD_TEST_WORK/loft-edit-inputs.mitcad" || exit 1
MITCAD_TEST_INPUT=$here/ui-scripts/loft-edit-inputs.mitcad-ui MITCAD_TEST_STEP_MS=100 \
  ui_run_app loft-edit-inputs --ui=qt --no-recovery --no-mcp --open "$MITCAD_TEST_WORK/loft-edit-inputs.mitcad"
ui_expect_log '^Edited F9$' 'the loft along a three-curve centerline edited without a change'
ui_expect_log '^Edited F11$' 'the loft with rails chained differently edited without a change'
ui_expect_log '^Edited F12$' 'the surface loft along a centerline edited without a change'
ui_expect_log 'Rail 2 is a path of fixed geometry, which the panel cannot pick[.]' 'the fixed rail named in the notice'
ui_expect_log '^TestDriver: done' 'the inputs kept, the fixed rail named, in the strip and the History list'
ui_expect_no_log 'TestDriver: FAIL' 'no failed loft edit assertion'
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt saved lofts edited in their panels, a fixed rail named in the notice'
