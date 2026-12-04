#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/browser/ParametersDialog.cpp app/browser/ParametersDialog.hpp app/browser/DocumentHost.hpp
# check-all sources: app/MainWindow.cpp app/framework/CommandRegistry.cpp app/framework/TestDriver.cpp tools/cli
# check-all sources: tools/ui-scripts/parameters-undo-delete.mitcad-ui tools/ui-scripts/parameters-undo-delete.json
# Undo, Redo and Delete in Edit Parameters on macOS (mitcad#3386, the
# follow-up of mitcad#3177): the shared input script
# tools/ui-scripts/parameters-undo-delete.mitcad-ui with the Mac's keys,
# Redo as Cmd+Shift+Z (for Ctrl+Y) and the Mac keyboard's Delete,
# Backspace (for Delete); Qt's ctrl is the Command key. Each action is one
# undo step: Cmd+Z from the table undoes once, not also through the menu
# bar's Undo.
# Usage: tools/ui-macos-parameters-undo-delete-test.sh <app> <mitcad-cli> <output>
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" -ne 3 ]; then
  echo 'usage: ui-macos-parameters-undo-delete-test.sh <app> <mitcad-cli> <output>' >&2
  exit 2
fi
ui_init "$1" "$3"
cli=$2
UI_TIMEOUT=240
export MITCAD_TEST_WORK=$UI_OUT/files
mkdir -p "$MITCAD_TEST_WORK"
"$cli" run "$here/ui-scripts/parameters-undo-delete.json" --save "$MITCAD_TEST_WORK/parameters-undo-delete.mitcad" \
  > "$UI_OUT/setup.log" 2>&1 || { cat "$UI_OUT/setup.log" >&2; exit 1; }
sed -e 's/^key ctrl+y$/key ctrl+shift+z/' -e 's/^key Delete$/key Backspace/' \
  "$here/ui-scripts/parameters-undo-delete.mitcad-ui" > "$MITCAD_TEST_WORK/workflow.mitcad-ui"
MITCAD_TEST_INPUT=$MITCAD_TEST_WORK/workflow.mitcad-ui MITCAD_TEST_STEP_MS=100 \
  ui_run_app parameters-undo-delete --ui=qt --no-recovery --no-mcp \
  --open "$MITCAD_TEST_WORK/parameters-undo-delete.mitcad"
ui_expect_log 'Parameters window: Undo by its key' 'Cmd+Z reaches the design from the table'
ui_expect_log 'Parameters window: Redo by its key' 'Cmd+Shift+Z reaches the design from the table'
ui_expect_log 'Deleted user parameter spare by the context menu' "an unused parameter deleted by its row's menu"
ui_expect_log 'Deleted user parameter spare by the Delete key' 'an unused parameter deleted by Backspace'
ui_expect_log 'Parameters Delete key refused for used: ' "a used parameter's Backspace refused"
ui_expect_log '^TestDriver: done' 'Undo, Redo and Delete in Edit Parameters'
ui_expect_no_log 'TestDriver: FAIL' 'no failed step'
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt Edit Parameters Undo, Redo and Delete'
