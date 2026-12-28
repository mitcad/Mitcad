#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/MainWindow.cpp app/WindowManager.cpp app/drawings/DrawingWorkspace.cpp app/drawings/DrawingsPanel.cpp
# check-all sources: app/drawings/MainWindowDrawings.cpp app/drawings/TitleBlockEditor.cpp app/framework/TestDriver.cpp tools/cli
# check-all sources: tools/ui-scripts/drawing-title-block-left.mitcad-ui tools/ui-scripts/drawing-sheet-rows.json
# A title block being edited with changes when another drawing or sheet is
# chosen, or the design is closed (mitcad#6418, GitHub mitcad/Mitcad#1890)
# through the real UI, the shared input script
# tools/ui-scripts/drawing-title-block-left.mitcad-ui (also run by
# tools/ui-windows-drawing-title-block-left-test.ps1) on a design that
# mitcad-cli makes (tools/ui-scripts/drawing-sheet-rows.json), in the
# Floating and the Docked layout, whose Drawings card and Drawings dock are
# laid out in ways of their own: another drawing and Create Drawing ask
# first; another sheet, Add Sheet and Delete Sheet keep the changes as Done
# does; Close, New Design in the current window and Exit ask first. An
# unchanged title block is not asked about. The script ends with MitCad's
# own quit, so the driver does not reach its end.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-drawing-title-block-left-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-drawing-title-block-left.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_INPUT=$here/ui-scripts/drawing-title-block-left.mitcad-ui
"$cli" run "$here/ui-scripts/drawing-sheet-rows.json" --save "$work/sheets.mitcad" || exit 1
ui_start_display

for chrome in floating docked; do
  ui_layout_pass "$chrome" || continue
  ui_start_app --ui=qt --no-mcp --chrome="$chrome" --open "$work/sheets.mitcad"
  for _ in $(seq 1 600); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$chrome: the driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; ui_fail "$chrome: MitCad failed"; exit 1; }
  UI_RUNNER=""
  grep -q '^TestDriver: FAIL' "$UI_LOG" && { cat "$UI_LOG" >&2; ui_fail "$chrome: a failed driver step"; exit 1; }
  grep -q 'TestDriver: done' "$UI_LOG" && ui_fail "$chrome: the driver reached its end: MitCad did not quit"
  ui_expect_log 'Title block changes: kept in the drawing' "$chrome: another sheet keeps the changes"
  ui_expect_log 'Document windows closed: empty process registry' "$chrome: MitCad quit without asking about an unchanged title block"
done
ui_finish 'UI drawing: a title block being edited is not lost with its drawing, sheet or design'
