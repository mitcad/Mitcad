#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/MainWindow.cpp app/framework/TestDriver.cpp app/framework/TestDriverSketch.cpp app/framework/TestDriverModel.cpp tools/cli
# check-all sources: core/model-api/src/drafting_select.rs core/model-api/src/drafting_line.rs core/drafting/src/select core/drafting/src/select.rs core/drafting/src/command
# check-all sources: tools/ui-scripts/drafting-keys-6791.mitcad-ui tools/ui-scripts/drafting-sketch-mode.json
# Delete and Cmd+Z in 2D drafting (mitcad#6791): the shared input script
# tools/ui-scripts/drafting-keys-6791.mitcad-ui of
# tools/ui-drafting-keys-6791-test.sh in the Qt frontend, in the Floating
# layout: a line erased and brought back on the Model tab, the typed text's
# own keys, the keys while a command runs, in Sketch Mode and on a sheet.
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" != 3 ]; then
  echo 'usage: ui-macos-drafting-keys-6791-test.sh <app> <cli> <output>' >&2
  exit 2
fi
ui_init "$1" "$3"
cli=$2
UI_TIMEOUT=180
export MITCAD_TEST_WORK=$UI_OUT/files
mkdir -p "$MITCAD_TEST_WORK"
"$cli" run "$here/ui-scripts/drafting-sketch-mode.json" --save "$MITCAD_TEST_WORK/drafting.mitcad" || exit 1
MITCAD_TEST_INPUT=$here/ui-scripts/drafting-keys-6791.mitcad-ui \
  ui_run_app drafting-keys-6791 --ui=qt --chrome=floating --no-recovery --no-mcp \
  --open "$MITCAD_TEST_WORK/drafting.mitcad"
ui_expect_log '^Drafting Delete: 1 selected$' 'Delete took the selected line'
ui_expect_log '^Undo: Erase in the model space of Drawing1$' 'Cmd+Z brought the line back on the Model tab'
ui_expect_log '^Drafting command ended by Undo or Redo: line$' 'Cmd+Z ended the running Line'
ui_expect_log '^Undo: Erase in the paper space of Sheet1 of Drawing1$' "Cmd+Z brought the sheet's line back"
ui_expect_log '^TestDriver: done' 'the keys erased, undid and edited the typed text'
ui_expect_no_log 'TestDriver: FAIL' 'no failed assertion'
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt drafting keys'
