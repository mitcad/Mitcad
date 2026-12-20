#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/FormCommands.cpp app/commands/FormCage.cpp app/commands/FormCage.hpp
# check-all sources: app/commands/MoveDragMotion.cpp app/framework/ManipulatorOverlay.cpp
# check-all sources: app/framework/CommandSession.cpp app/framework/Command.hpp app/view/FormCageOverlay.cpp
# check-all sources: core/subdiv core/model-api/src/form.rs tools/ui-scripts/form-transform.mitcad-ui
# Edit Form's Transform (mitcad#5529) on macOS, as
# tools/ui-form-transform-test.sh on Linux: the shared steps
# tools/ui-scripts/form-transform.mitcad-ui in an empty design in the Qt
# frontend (a Form from a box cage, Edit Form opening on Transform; a face
# of the top picked shows three arrows, three rings and three plane squares
# at its middle; Z Angle 45 and Z Distance 5 applied make one undo step
# that Undo Last Edit takes back whole; the XY square dragged moves both
# distances).
# Usage: tools/ui-macos-form-transform-test.sh <app> <mitcad-cli> <output>
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=tools/ui-macos-lib.sh
. "$here/ui-macos-lib.sh"
if [ "$#" != 3 ]; then
  echo 'usage: ui-macos-form-transform-test.sh <app> <cli> <output>' >&2
  exit 2
fi
ui_init "$1" "$3"
UI_TIMEOUT=300
export MITCAD_TEST_WORK=$UI_OUT/files
rm -rf "$MITCAD_TEST_WORK"
mkdir -p "$MITCAD_TEST_WORK"
MITCAD_TEST_INPUT=$here/ui-scripts/form-transform.mitcad-ui MITCAD_TEST_STEP_MS=100 \
  ui_run_app form-transform --ui=qt --no-recovery --no-mcp
ui_expect_log 'Handle world Edit Form tx[+]ty: plane at' "the XY plane square at the picks' middle"
ui_expect_log 'Form edit Transform in Form1: done: [{]"angles":' 'Transform applied as one form.transform'
ui_expect_log 'Form edit Form1: picked vertices about' 'the picked face turned and moved'
ui_expect_log 'Form edit undone: 0 edit[(]s[)] left' 'Undo Last Edit took the whole transform back'
ui_expect_log 'Manipulator Edit Form tx[+]ty dragged to' 'the XY plane square dragged'
ui_expect_log '^TestDriver: done' "a Form's face turned and moved by Transform in one undo step"
ui_expect_no_log 'TestDriver: FAIL' 'no failed Form Transform assertion'
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt Form Transform'
