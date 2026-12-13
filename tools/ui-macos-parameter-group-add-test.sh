#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/browser/ParametersDialog.cpp tools/cli
# check-all sources: tools/ui-scripts/parameter-group-add.mitcad-ui tools/ui-scripts/parameter-group-add.json
# A group's Add User Parameter in Edit Parameters (mitcad#4495): the shared
# input script tools/ui-scripts/parameter-group-add.mitcad-ui of
# tools/ui-parameter-group-add-test.sh in the Qt frontend, on the design
# that mitcad-cli makes (tools/ui-scripts/parameter-group-add.json): a
# closed group opened for an empty row at its top, two groups of the same
# name told apart by their paths, Edit Formula… in an empty group, an
# unfinished row kept, Move to Group, Undo and Redo.
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" != 3 ]; then
  echo 'usage: ui-macos-parameter-group-add-test.sh <app> <cli> <output>' >&2
  exit 2
fi
ui_init "$1" "$3"
cli=$2
UI_TIMEOUT=240
export MITCAD_TEST_WORK=$UI_OUT/files
mkdir -p "$MITCAD_TEST_WORK"
"$cli" run "$here/ui-scripts/parameter-group-add.json" --save "$MITCAD_TEST_WORK/parameter-group-add.mitcad" || exit 1
MITCAD_TEST_INPUT=$here/ui-scripts/parameter-group-add.mitcad-ui MITCAD_TEST_STEP_MS=100 \
  ui_run_app parameter-group-add --ui=qt --no-recovery --no-mcp --open "$MITCAD_TEST_WORK/parameter-group-add.mitcad"
ui_expect_log '^Parameters add user parameter in group Bracket: group Bracket opened' 'a closed group opens for its new row'
ui_expect_log '^Created user parameter angle = 30 mm [(]mm[)] in the new row of group Bracket$' 'Enter makes the parameter in the group'
ui_expect_log '^Created user parameter zeta = 5 mm [(]mm[)] in the new row of group Frame/Bracket$' 'the full path tells the groups apart'
ui_expect_log ' in the new row of group Empty$' 'Edit Formula makes the parameter in the empty group'
ui_expect_log '^Created user parameter tail = 3 mm [(]mm[)] in the new row$' 'the button still uses the row of User Parameters'
ui_expect_log '^Created user parameter half = 50 mm [(]mm[)] in the new row of group Bracket$' 'the kept row is finished in its group'
ui_expect_log '^TestDriver: done' 'a group context menu adds user parameters in the group'
ui_expect_no_log 'TestDriver: FAIL' 'no failed assertion'
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt parameter group add'
