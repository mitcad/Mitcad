#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/symbols app/drawings/DrawingWorkspaceSymbols.cpp app/drawings/DrawingWorkspaceDraft.cpp
# check-all sources: app/drawings/DraftCommandLine.cpp app/drawings/DrawingWorkspaceSelectDialogs.cpp
# check-all sources: app/framework/TestDriver.cpp app/framework/GlassCard.cpp tools/cli
# check-all sources: core/drafting/src/symbols core/drafting/src/symbols.rs core/drafting/src/command/symbol_cmd.rs
# check-all sources: core/model/src/symbol_library.rs core/model-api/src/symbols.rs core/model-api/src/drafting_line.rs
# check-all sources: tools/ui-scripts/symbols-drawing.mitcad-ui tools/ui-scripts/symbols-drawing.json
# The Symbol Library in a drawing (mitcad#6225) on macOS, as
# tools/ui-symbols-drawing-test.sh on Linux: the shared steps
# tools/ui-scripts/symbols-drawing.mitcad-ui on the design mitcad-cli makes,
# in the Floating and the Docked layout, each with an empty My Library:
# on the Model tab and on a sheet Export as Symbol with
# its base point clicked, Add Symbol's card, the command line's SY with the
# quick search and a tag asked, Update from Library in the right-click menu,
# and the Symbol Library window over the drawing.
# Exit status: 0 passed, 1 failed, 2 wrong usage, 77 skipped (no window
# server).
# Usage: tools/ui-macos-symbols-drawing-test.sh <app> <mitcad-cli> [output directory]
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=tools/ui-macos-lib.sh
. "$here/ui-macos-lib.sh"
if [ "$#" -lt 2 ] || [ "$#" -gt 3 ]; then
  echo "usage: $0 <app> <mitcad-cli> [output directory]" >&2
  exit 2
fi
ui_init "$1" "${3:-ui-macos-symbols-drawing}"
UI_TIMEOUT=150
cli=$(cd "$(dirname "$2")" && pwd)/$(basename "$2")

# run <layout>: the shared steps on a fresh design, with a My Library of
# its own.
run() {
  local name=$1
  local work=$UI_OUT/files-$1
  echo "--- $name"
  mkdir -p "$work"
  export MITCAD_PRINT_LIBRARY_DIR=$UI_ROOT/print-library-$name
  "$cli" run "$here/ui-scripts/symbols-drawing.json" --save "$work/drawing.mitcad" > "$UI_OUT/setup.log" 2>&1 || {
    cat "$UI_OUT/setup.log" >&2
    ui_fail "mitcad-cli: the design ($name)"
    return
  }
  MITCAD_TEST_WORK=$work MITCAD_TEST_INPUT=$here/ui-scripts/symbols-drawing.mitcad-ui \
    ui_run_app "symbols-drawing-$name" --ui=qt --no-recovery --no-mcp --no-native-dialogs --chrome="$name" \
    --open "$work/drawing.mitcad"
  ui_expect_no_log '^TestDriver: FAIL' "no failed driver assertion ($name)"
  ui_expect_log 'Export as Symbol saved: Bracket in design' "Export as Symbol saved the selection in This Design ($name)"
  ui_expect_log '"undo":"Add Symbol in the model space of Drawing1"' "symbols placed on the Model tab ($name)"
  ui_expect_log '"undo":"Add Symbol in the paper space of Sheet1 of Drawing1"' "a symbol placed on the sheet ($name)"
  ui_expect_log 'Symbol search chosen: Contactor and Relay Coil' "SY and the quick search ($name)"
  ui_expect_log 'Export as Symbol saved: Rule in my' "the sheet's line saved in My Library ($name)"
  ui_expect_log 'TestDriver: done' "every step passed ($name)"
}

run floating
run docked
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: UI macOS Symbol Library in a drawing'
