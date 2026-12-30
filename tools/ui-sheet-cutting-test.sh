#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/framework/LengthField.cpp app/framework/SheetStockFields.cpp app/drawings/NestFlatPatternsDialog.cpp app/drawings/CutSheetCutting.cpp app/drawings/DrawingWorkspace.cpp app/cam/NestPartsDialog.cpp app/cam/MainWindowCamNest.cpp core/model-api/src/cut_sheets/kerf.rs core/model-api/src/cut_sheets/packing.rs core/model-api/src/cut_sheets/nest.rs core/model-drawing/src/nesting.rs app/framework/TestDriver.cpp tools/cli
# check-all sources: tools/ui-scripts/sheet-cutting.mitcad-ui tools/ui-scripts/sheet-cutting.json
# The windows of sheet cutting (mitcad#7222): Nest Flat Patterns, the cut
# sheet's panel with its dialogs, and Nest Parts, with the same fields in
# each: lengths in the design's unit or as expressions, the kerf From Rules
# or an own one, and a layout out of date nested again. The shared steps
# tools/ui-scripts/sheet-cutting.mitcad-ui on the design that mitcad-cli
# makes (tools/ui-scripts/sheet-cutting.json), in millimetres and in inches,
# in the Floating and then the Docked layout.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sheet-cutting-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-sheet-cutting.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=50
export MITCAD_TEST_INPUT=$here/ui-scripts/sheet-cutting.mitcad-ui
"$cli" run "$here/ui-scripts/sheet-cutting.json" --save "$work/sheet-cutting.mitcad" || exit 1
ui_start_display
for chrome in floating docked; do
  ui_layout_pass "$chrome" || continue
  # A copy each: the second start opens the design as it was made.
  cp -f "$work/sheet-cutting.mitcad" "$work/sheet-cutting-$chrome.mitcad"
  ui_start_app --ui=qt --no-mcp "--chrome=$chrome" --open "$work/sheet-cutting-$chrome.mitcad"
  for _ in $(seq 1 450); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "the sheet-cutting script timed out ($chrome)"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'TestDriver: done' "every step of the script ($chrome)"
done
ui_finish 'UI sheet-cutting'
