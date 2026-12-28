#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/MainWindow.cpp app/browser/BrowserController.cpp app/drawings/DrawingWorkspace.cpp
# check-all sources: app/drawings/DrawingsPanel.cpp app/drawings/MainWindowDrawings.cpp app/drawings/TitleBlockEditor.cpp
# check-all sources: app/framework/TestDriver.cpp tools/cli core/model/src/document/sheet_after_step.rs
# check-all sources: core/model-api/src/drawing_sheet_after.rs
# check-all sources: tools/ui-scripts/drawing-title-block-gone.mitcad-ui tools/ui-scripts/drawing-sheet-rows.json
# A title block being edited when Undo, Redo or Delete takes its sheet or
# its drawing away (mitcad#6420, GitHub mitcad/Mitcad#1890) through the real
# UI, the shared input script
# tools/ui-scripts/drawing-title-block-gone.mitcad-ui (also run by
# tools/ui-windows-drawing-title-block-gone-test.ps1) on a design that
# mitcad-cli makes (tools/ui-scripts/drawing-sheet-rows.json), in the
# Floating and the Docked layout, whose Drawings card and Drawings dock are
# laid out in ways of their own: Undo and Redo ask before changes are lost
# and follow a sheet that only moves; Delete of the drawing keeps them as
# Done does. An unchanged title block is not asked about.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-drawing-title-block-gone-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-drawing-title-block-gone.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_INPUT=$here/ui-scripts/drawing-title-block-gone.mitcad-ui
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
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; ui_fail "$chrome: the driver failed"; exit 1; }
  ui_expect_log 'TestDriver: done' "$chrome: a changed title block is asked about or kept before its sheet goes, an unchanged one is not"
done
ui_finish 'UI drawing: a title block being edited is not lost with Undo, Redo or Delete of its drawing'
