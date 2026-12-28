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
# Symbols on a drawing's sheet (mitcad#7453) on macOS, as
# tools/ui-symbols-sheet-7453-test.sh on Linux: the shared steps
# tools/ui-scripts/symbols-sheet-7453.mitcad-ui on the design mitcad-cli
# makes, in the Floating layout: Add Symbol's points on the sheet's grid and
# on a view's edges, ended by Esc, a right click and Enter on the sheet; a
# placed symbol hovered, selected, dragged onto the grid, turned in
# Properties and deleted.
# Exit status: 0 passed, 1 failed, 2 wrong usage, 77 skipped (no window
# server).
# Usage: tools/ui-macos-symbols-sheet-7453-test.sh <app> <mitcad-cli> [output directory]
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=tools/ui-macos-lib.sh
. "$here/ui-macos-lib.sh"
if [ "$#" -lt 2 ] || [ "$#" -gt 3 ]; then
  echo "usage: $0 <app> <mitcad-cli> [output directory]" >&2
  exit 2
fi
ui_init "$1" "${3:-ui-macos-symbols-sheet-7453}"
UI_TIMEOUT=100
cli=$(cd "$(dirname "$2")" && pwd)/$(basename "$2")
work=$UI_OUT/files
mkdir -p "$work"
export MITCAD_PRINT_LIBRARY_DIR=$UI_ROOT/print-library
"$cli" run "$here/ui-scripts/symbols-sheet-7453.json" --save "$work/drawing.mitcad" > "$UI_OUT/setup.log" 2>&1 || {
  cat "$UI_OUT/setup.log" >&2
  ui_fail 'mitcad-cli: the design'
  exit 1
}
MITCAD_TEST_WORK=$work MITCAD_TEST_INPUT=$here/ui-scripts/symbols-sheet-7453.mitcad-ui \
  ui_run_app symbols-sheet-7453 --ui=qt --no-recovery --no-mcp --no-native-dialogs --chrome=floating \
  --open "$work/drawing.mitcad"
ui_expect_no_log '^TestDriver: FAIL' 'no failed driver assertion'
ui_expect_log 'Drawing Esc: ends symbol' 'Esc on the sheet ended Add Symbol'
ui_expect_log '"undo":"Move in the paper space of Sheet1 of Drawing1"' 'a placed symbol dragged on the sheet'
ui_expect_log 'TestDriver: done' 'every step passed'
[ "$UI_FAILURES" = 0 ] || exit 1
echo "PASS: UI macOS symbols on a drawing's sheet"
