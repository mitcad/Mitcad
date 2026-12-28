#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/SweepCommands.cpp app/commands/SurfaceCommands.cpp app/commands/LoftEdit.cpp
# check-all sources: app/commands/LoftEnds.cpp app/MainWindow.cpp app/framework/CommandRegistry.cpp
# check-all sources: app/browser/TimelineHistoryList.cpp core/model/src/features/loft.rs tools/cli
# check-all sources: tools/ui-scripts/loft-edit-inputs.mitcad-ui tools/ui-scripts/loft-edit-inputs.json
# check-all sources: app/commands/LoftPanelExtras.cpp app/framework/Selection.cpp
# Saved lofts edited in their panels (mitcad#4625, mitcad#4669, GitHub
# mitcad/Mitcad#1608): the shared input script
# tools/ui-scripts/loft-edit-inputs.mitcad-ui of
# tools/ui-loft-edit-inputs-test.sh in the Qt frontend. A loft of four
# profiles along a Centerline of three curves, a loft whose rails are
# chained differently and a surface loft along a Centerline keep their
# inputs through OK; a loft with a rail of fixed geometry opens with the
# rail as a kept row; from the timeline's strip and the History list.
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
# No hints in the message band, as on Linux (mitcad#7357).
mkdir -p "$MITCAD_SETTINGS_DIR/mitcad.org"
printf '[view]\nmessageBandHints=false\n' > "$MITCAD_SETTINGS_DIR/mitcad.org/Mitcad.ini"
MITCAD_TEST_INPUT=$here/ui-scripts/loft-edit-inputs.mitcad-ui \
  ui_run_app loft-edit-inputs --ui=qt --no-recovery --no-mcp --open "$MITCAD_TEST_WORK/loft-edit-inputs.mitcad"
ui_expect_log '^Edited F9$' 'the loft along a three-curve centerline edited without a change'
ui_expect_log '^Edited F11$' 'the loft with rails chained differently edited without a change'
ui_expect_log '^Edited F12$' 'the surface loft along a centerline edited without a change'
ui_expect_log '^Loft: rail 2 kept as saved$' 'the fixed rail kept as a saved row'
ui_expect_log '^Edited F13$' 'the loft with a fixed rail edited, the rail kept and then removed'
ui_expect_log '^TestDriver: done' 'the inputs kept, the fixed rail kept or removed, in the strip and the History list'
ui_expect_no_log 'TestDriver: FAIL' 'no failed loft edit assertion'
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt saved lofts edited in their panels, a fixed rail kept as a saved row'
