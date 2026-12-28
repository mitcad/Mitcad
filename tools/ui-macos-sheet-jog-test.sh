#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/SheetCommands.cpp app/commands/JogFigure.cpp app/framework/NoteFigure.cpp
# check-all sources: core/model/src/features/sheet_jog.rs core/model/src/sheet/folded/jog.rs core/model/src/sheet/folded/bends.rs tools/cli
# check-all sources: tools/ui-scripts/sheet-jog.mitcad-ui tools/ui-scripts/sheet-jog.json
# Jog, a step in a sheet (mitcad#7240) on macOS, through the test driver, as
# tools/ui-sheet-jog-test.sh on Linux: the shared steps
# tools/ui-scripts/sheet-jog.mitcad-ui in the Floating and the Docked
# layout: a face and a
# line on it picked, the step previewed with its Offset and Angle as
# dimensions in the view; the figure that follows Measured, in light and
# dark; an Offset too small for the bends refused with a button that sets
# the least that fits; the Offset's arrow dragged; OK, and an edit from the
# timeline.
# Exit status: 0 passed, 1 failed, 2 wrong usage, 77 skipped (no window
# server).
# Usage: tools/ui-macos-sheet-jog-test.sh <app> <mitcad-cli> [output directory]
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=tools/ui-macos-lib.sh
. "$here/ui-macos-lib.sh"
if [ "$#" -lt 2 ] || [ "$#" -gt 3 ]; then
  echo "usage: $0 <app> <mitcad-cli> [output directory]" >&2
  exit 2
fi
ui_init "$1" "${3:-ui-macos-sheet-jog}"
UI_TIMEOUT=300
cli=$(cd "$(dirname "$2")" && pwd)/$(basename "$2")

# run <chrome>: the shared steps on a fresh design in a folder of its own,
# the app started on it in that layout.
run() {
  local name=$1
  local work=$UI_OUT/files-$1
  echo "--- $name"
  mkdir -p "$work"
  "$cli" run "$here/ui-scripts/sheet-jog.json" --save "$work/sheet-jog.mitcad" > "$UI_OUT/setup.log" 2>&1 || {
    cat "$UI_OUT/setup.log" >&2
    ui_fail "mitcad-cli: the design ($name)"
    return
  }
  MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=70 \
    MITCAD_TEST_INPUT=$here/ui-scripts/sheet-jog.mitcad-ui \
    ui_run_app "sheet-jog-$1" --ui=qt --no-recovery --no-mcp --chrome="$1" --open "$work/sheet-jog.mitcad"
  ui_expect_no_log '^TestDriver: FAIL' "no failed driver assertion ($name)"
  ui_expect_log '^Jog: the least offset 8 mm taken$' "the least offset offered and taken ($name)"
  ui_expect_log '^Added jog, offset 10 mm [(]outside[)]' "a step from its face and line to OK ($name)"
  ui_expect_log '^Edited F5' "the step edited from the timeline ($name)"
  ui_expect_log '^TestDriver: quit' "the figure, the handle and the volumes ($name)"
}

run floating
run docked
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: UI macOS Sheet jog'
