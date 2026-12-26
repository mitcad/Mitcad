#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/WeldCommands.cpp app/commands/WeldFigure.cpp app/framework/NoteFigure.cpp
# check-all sources: tools/ui-scripts/weld-figure.mitcad-ui tools/ui-scripts/weld-figure.json
# The Weld panel's figure and sizes (mitcad#6571) on macOS, through the test
# driver, as tools/ui-weld-figure-test.sh on Linux: the shared steps
# tools/ui-scripts/weld-figure.mitcad-ui in the Floating and the Docked
# layout.
# Exit status: 0 passed, 1 failed, 2 wrong usage, 77 skipped (no window
# server).
# Usage: tools/ui-macos-weld-figure-test.sh <app> <mitcad-cli> [output directory]
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=tools/ui-macos-lib.sh
. "$here/ui-macos-lib.sh"
if [ "$#" -lt 2 ] || [ "$#" -gt 3 ]; then
  echo "usage: $0 <app> <mitcad-cli> [output directory]" >&2
  exit 2
fi
ui_init "$1" "${3:-ui-macos-weld-figure}"
UI_TIMEOUT=300
cli=$(cd "$(dirname "$2")" && pwd)/$(basename "$2")

# run <chrome>: the shared steps on a fresh design in a folder of its own,
# the app started on it in that layout.
run() {
  local name=$1
  local work=$UI_OUT/files-$1
  echo "--- $name"
  mkdir -p "$work"
  "$cli" run "$here/ui-scripts/weld-figure.json" --save "$work/weld-figure.mitcad" > "$UI_OUT/setup.log" 2>&1 || {
    cat "$UI_OUT/setup.log" >&2
    ui_fail "mitcad-cli: the design ($name)"
    return
  }
  MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=70 \
    MITCAD_TEST_INPUT=$here/ui-scripts/weld-figure.mitcad-ui \
    ui_run_app "weld-figure-$1" --ui=qt --no-recovery --no-mcp --chrome="$1" --open "$work/weld-figure.mitcad"
  ui_expect_no_log '^TestDriver: FAIL' "no failed driver assertion ($name)"
  ui_expect_log '^Panel Weld figure figure: stake: Width, Width$' "the figure changes with Type ($name)"
  ui_expect_log '^Added weld [(]Fillet[)]' "a fillet by z1, z2 and s ($name)"
  ui_expect_log '^Edited F5' "a groove by s, Beta1 and Beta2 ($name)"
  ui_expect_log '^TestDriver: quit' "the figure, the sizes and the beads' names ($name)"
}

run floating
run docked
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: UI macOS Weld figure'
