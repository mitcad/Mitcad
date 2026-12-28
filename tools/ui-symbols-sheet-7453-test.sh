#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/symbols app/drawings/DrawingWorkspaceSymbols.cpp app/drawings/DrawingWorkspaceDraft.cpp
# check-all sources: app/drawings/DrawingWorkspaceSheetSelect.cpp app/drawings/DrawingWorkspaceSelect.cpp
# check-all sources: app/drawings/DrawingWorkspaceLayers.cpp app/drawings/DrawingSheetView.cpp app/drawings/DrawingSheetView.hpp
# check-all sources: app/drawings/DrawingWorkspace.cpp app/drawings/DraftSnap.cpp app/drawings/DraftSelection.cpp
# check-all sources: app/framework/TestDriver.cpp app/framework/TestDriverSketch.cpp tools/cli
# check-all sources: core/drafting/src/snap core/drafting/src/snap.rs core/drafting/src/command/symbol_cmd.rs
# check-all sources: core/model-api/src/drafting_snap.rs core/model-api/src/drafting.rs core/model-api/src/drafting_line.rs
# check-all sources: tools/ui-scripts/symbols-sheet-7453.mitcad-ui tools/ui-scripts/symbols-sheet-7453.json
# Symbols on a drawing's sheet (mitcad#7453) through the real UI, the shared
# input script tools/ui-scripts/symbols-sheet-7453.mitcad-ui (also run by
# tools/ui-windows-symbols-sheet-7453-test.ps1 and
# tools/ui-macos-symbols-sheet-7453-test.sh) on the design that mitcad-cli
# makes (tools/ui-scripts/symbols-sheet-7453.json): Add Symbol's points on
# the sheet's grid and on a view's edges, ended by Esc, a right click and
# Enter on the sheet; a placed symbol hovered, selected, dragged onto the
# grid, turned in Properties and deleted. One start, in the Floating layout:
# the sheet is the same widget in both.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-symbols-sheet-7453-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
trap ui_cleanup EXIT
# In the test's own data folder, which ui_cleanup takes away.
work=$UI_DATA/symbols-sheet
mkdir -p "$work"
export MITCAD_TEST_WORK=$work MITCAD_PRINT_LIBRARY_DIR=$work/library
export MITCAD_TEST_STEP_MS=60
export MITCAD_TEST_INPUT=$here/ui-scripts/symbols-sheet-7453.mitcad-ui
"$cli" run "$here/ui-scripts/symbols-sheet-7453.json" --save "$work/drawing.mitcad" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --no-recovery --chrome=floating --open "$work/drawing.mitcad"
for _ in $(seq 1 450); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'the driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
UI_RUNNER=""
ui_expect_log 'Drawing Esc: ends symbol' 'Esc on the sheet ended Add Symbol'
ui_expect_log '"undo":"Move in the paper space of Sheet1 of Drawing1"' 'a placed symbol dragged on the sheet'
ui_expect_log 'TestDriver: done' 'every step passed'
ui_finish "UI symbols on a drawing's sheet"
