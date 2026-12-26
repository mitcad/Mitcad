#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/MainWindow.cpp app/framework/TestDriver.cpp app/framework/TestDriverSketch.cpp app/framework/TestDriverModel.cpp tools/cli
# check-all sources: core/model-api/src/drafting_select.rs core/model-api/src/drafting_line.rs core/drafting/src/select core/drafting/src/select.rs core/drafting/src/command
# check-all sources: tools/ui-scripts/drafting-keys-6791.mitcad-ui tools/ui-scripts/drafting-sketch-mode.json
# Delete and Ctrl+Z in 2D drafting (mitcad#6791, cloud report 2473) through
# the real UI in the reporter's Floating layout, the shared input script
# tools/ui-scripts/drafting-keys-6791.mitcad-ui (also run by
# tools/ui-windows-drafting-keys-6791-test.ps1 and
# tools/ui-macos-drafting-keys-6791-test.sh) on a drawing with an empty model
# space: on the Model tab a line drawn, clicked, erased by Delete and brought
# back by Ctrl+Z, with the focus on the drawing area and in the command
# line's empty field; the typed text's own keys; the keys while a command
# runs, in Sketch Mode and on a sheet.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-drafting-keys-6791-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-drafting-keys-6791.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
"$cli" run "$here/ui-scripts/drafting-sketch-mode.json" --save "$work/drafting.mitcad" || exit 1
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/drafting-keys-6791.mitcad-ui
ui_start_display
ui_icons_only
ui_start_app --ui=qt --no-mcp --chrome=floating --open "$work/drafting.mitcad"
for _ in $(seq 1 600); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'drafting keys driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Drafting Delete: 1 selected' 'Delete took the selected line'
ui_expect_log 'Undo: Erase in the model space of Drawing1' 'Ctrl+Z brought the line back on the Model tab'
ui_expect_log 'Drafting command ended by Undo or Redo: line' 'Ctrl+Z ended the running Line'
ui_expect_log 'Undo: Erase in the paper space of Sheet1 of Drawing1' "Ctrl+Z brought the sheet's line back"
ui_expect_log 'TestDriver: done' 'the keys erased, undid and edited the typed text'
ui_finish 'UI drafting keys'
