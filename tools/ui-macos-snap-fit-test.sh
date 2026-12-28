#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/PlasticCommands.cpp app/commands/SnapFitInputs.cpp app/commands/SnapFitFigure.cpp
# check-all sources: core/model/src/features/plastic.rs core/model/src/features/plastic/foot.rs tools/cli
# check-all sources: tools/ui-scripts/snap-fit.mitcad-ui tools/ui-scripts/snap-fit.json
# Plastic Feature's Snap Fit (mitcad#6982) on macOS, through the test driver,
# as tools/ui-snap-fit-test.sh on Linux: the shared steps
# tools/ui-scripts/snap-fit.mitcad-ui in the Floating and the Docked layout.
# Exit status: 0 passed, 1 failed, 2 wrong usage, 77 skipped (no window
# server).
# Usage: tools/ui-macos-snap-fit-test.sh <app> <mitcad-cli> [output directory]
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=tools/ui-macos-lib.sh
. "$here/ui-macos-lib.sh"
if [ "$#" -lt 2 ] || [ "$#" -gt 3 ]; then
  echo "usage: $0 <app> <mitcad-cli> [output directory]" >&2
  exit 2
fi
ui_init "$1" "${3:-ui-macos-snap-fit}"
UI_TIMEOUT=240
cli=$(cd "$(dirname "$2")" && pwd)/$(basename "$2")

# run <chrome>: the shared steps on a fresh design in a folder of its own,
# the app started on it in that layout.
run() {
  local name=$1
  local work=$UI_OUT/files-$1
  echo "--- $name"
  mkdir -p "$work"
  "$cli" run "$here/ui-scripts/snap-fit.json" --save "$work/snap-fit.mitcad" > "$UI_OUT/setup.log" 2>&1 || {
    cat "$UI_OUT/setup.log" >&2
    ui_fail "mitcad-cli: the design ($name)"
    return
  }
  MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=70 \
    MITCAD_TEST_INPUT=$here/ui-scripts/snap-fit.mitcad-ui \
    ui_run_app "snap-fit-$1" --ui=qt --no-recovery --no-mcp --chrome="$1" --open "$work/snap-fit.mitcad"
  ui_expect_no_log '^TestDriver: FAIL' "no failed driver assertion ($name)"
  ui_expect_log '^Snap Fit catch toward face F1:side2' "square to the wall beside the click ($name)"
  ui_expect_log '^Snap Fit point 1 dragged to ' "the handle moves the point ($name)"
  ui_expect_log '^Added plastic feature [(]Snap Fit[)]' "snap fits added ($name)"
  ui_expect_log '^TestDriver: quit' "the placements, the points and the windows ($name)"
}

run floating
run docked
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: UI macOS Snap Fit'
