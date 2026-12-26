#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/symbols app/sketch/SketchSymbols.cpp app/sketch/SketchController.cpp app/MainWindow.cpp
# check-all sources: app/framework/TestDriver.cpp app/framework/GlassCard.cpp app/resources/layout/default.json tools/cli
# check-all sources: core/drafting/src/symbols core/drafting/src/symbols.rs core/sketch/src/symbol_blocks.rs core/model/src/symbol_library.rs
# check-all sources: core/model-commands/src/document/symbols.rs core/model-api/src/symbols.rs
# check-all sources: tools/ui-scripts/symbols-sketch.mitcad-ui tools/ui-scripts/symbols-sketch.json
# The Symbol Library in a sketch (mitcad#6225) on macOS, as
# tools/ui-symbols-sketch-test.sh on Linux: the shared steps
# tools/ui-scripts/symbols-sketch.mitcad-ui on the design mitcad-cli makes,
# in the Floating and the Docked layout, each with an empty My Library:
# Export as Symbol into My Library and This Design, Add
# Symbol's card, the quick search by its key, a library's symbol replaced and
# the placed ones updated from the right-click menu, and the Symbol Library
# window (rename, group, copy, delete, one file out and in).
# Exit status: 0 passed, 1 failed, 2 wrong usage, 77 skipped (no window
# server).
# Usage: tools/ui-macos-symbols-sketch-test.sh <app> <mitcad-cli> [output directory]
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=tools/ui-macos-lib.sh
. "$here/ui-macos-lib.sh"
if [ "$#" -lt 2 ] || [ "$#" -gt 3 ]; then
  echo "usage: $0 <app> <mitcad-cli> [output directory]" >&2
  exit 2
fi
ui_init "$1" "${3:-ui-macos-symbols-sketch}"
ui_fixture_documents
UI_TIMEOUT=150
cli=$(cd "$(dirname "$2")" && pwd)/$(basename "$2")

# run <layout>: the shared steps on a fresh design, with a My Library of
# its own.
run() {
  local name=$1
  local work
  echo "--- $name"
  # A warm build keeps earlier exports. Each layout needs a new path so
  # the export does not open a confirmation for an older run's file.
  work=$(mktemp -d "$UI_OUT/files-$name.XXXXXX") || {
    ui_fail "could not create the work directory ($name)"
    return
  }
  export MITCAD_PRINT_LIBRARY_DIR=$UI_ROOT/print-library-$name
  "$cli" run "$here/ui-scripts/symbols-sketch.json" --save "$work/slots.mitcad" > "$UI_OUT/setup.log" 2>&1 || {
    cat "$UI_OUT/setup.log" >&2
    ui_fail "mitcad-cli: the design ($name)"
    return
  }
  MITCAD_TEST_WORK=$work MITCAD_TEST_INPUT=$here/ui-scripts/symbols-sketch.mitcad-ui \
    ui_run_app "symbols-sketch-$name" --ui=qt --no-recovery --no-mcp --no-native-dialogs --chrome="$name" \
    --open "$work/slots.mitcad"
  ui_expect_no_log '^TestDriver: FAIL' "no failed driver assertion ($name)"
  ui_expect_log 'Export as Symbol saved: Angle in my' "Export as Symbol saved the outline in My Library ($name)"
  ui_expect_log 'Placed symbol my:' "the symbol of My Library placed in the sketch ($name)"
  ui_expect_log 'Placed symbol mitcad:el-lamp in Sketch1' "the quick search placed the lamp ($name)"
  ui_expect_log 'Update from Library in Sketch1: updated' "Update from Library changed the placed ones ($name)"
  ui_expect_log 'Symbol Library import: done' "the library written as a file and read back ($name)"
  ui_expect_log 'TestDriver: done' "every step passed ($name)"
}

run floating
run docked
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: UI macOS Symbol Library in a sketch'
