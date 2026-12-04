#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/browser/ParametersDialog.cpp app/browser/ParametersDialog.hpp app/browser/DocumentHost.hpp
# check-all sources: app/MainWindow.cpp app/framework/CommandRegistry.cpp app/framework/TestDriver.cpp tools/cli
# check-all sources: tools/ui-scripts/parameters-undo-delete.mitcad-ui tools/ui-scripts/parameters-undo-delete.json
# Undo, Redo and Delete in Edit Parameters (mitcad#3177, GitHub
# mitcad/Mitcad#1106 and #1107) through the real UI, the shared input
# script tools/ui-scripts/parameters-undo-delete.mitcad-ui (also run by the
# Windows wrapper) on a design that mitcad-cli makes
# (tools/ui-scripts/parameters-undo-delete.json):
#   - a parameter's expression committed with Enter, then undone with
#     Ctrl+Z and redone with Ctrl+Y while the table has the keyboard: the
#     parameter, the body it drives and the cell follow, one step each;
#   - Ctrl+Z in a cell's editor undoes the typing, not the design;
#   - an unused parameter deleted from its row's context menu and with the
#     Delete key, each brought back by one Undo;
#   - a used parameter's menu Delete disabled and its Delete key refused,
#     with the delete button's reason.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-parameters-undo-delete-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-parameters-undo-delete.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/parameters-undo-delete.mitcad-ui
"$cli" run "$here/ui-scripts/parameters-undo-delete.json" --save "$work/parameters-undo-delete.mitcad" > "$work/cli.log" 2>&1 ||
  { cat "$work/cli.log"; ui_fail "mitcad-cli: the design"; exit 1; }
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/parameters-undo-delete.mitcad"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'the parameters undo and delete driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; ui_fail 'the parameters undo and delete driver failed'; exit 1; }
ui_expect_log 'Parameters window: Undo by its key' 'Undo reaches the design from the table'
ui_expect_log 'Parameters window: Redo by its key' 'Redo reaches the design from the table'
ui_expect_log 'Deleted user parameter spare by the context menu' "an unused parameter deleted by its row's menu"
ui_expect_log 'Deleted user parameter spare by the Delete key' 'an unused parameter deleted by the Delete key'
ui_expect_log 'Parameters Delete key refused for used: ' "a used parameter's Delete key refused"
ui_expect_log 'TestDriver: done' 'Undo, Redo and Delete in Edit Parameters'
ui_finish 'UI Parameters window: Undo, Redo and Delete'
