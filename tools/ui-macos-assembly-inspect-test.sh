#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# The Assembly tab's Inspect group (mitcad#7585) on macOS, through the test
# driver: the shared steps tools/ui-scripts/assembly-inspect.mitcad-ui (also
# run by tools/ui-assembly-inspect-test.sh and
# tools/ui-windows-assembly-inspect-test.ps1) on the block and the plate of
# tools/ui-scripts/assembly-inspect.json, in the Floating and the Docked
# layout: every group in sight in a 1024 px wide window, Motion Study and
# Measure from their buttons, Interference from the menu, the group moved,
# hidden and brought back.
# Usage: tools/ui-macos-assembly-inspect-test.sh <app> <mitcad-cli> [output directory]
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" -lt 2 ] || [ "$#" -gt 3 ]; then
  echo "usage: $0 <app> <mitcad-cli> [output directory]" >&2
  exit 2
fi
ui_init "$1" "${3:-ui-macos-assembly-inspect}"
UI_TIMEOUT=180
files=$UI_OUT/files
mkdir -p "$files"
cli=$(cd "$(dirname "$2")" && pwd)/$(basename "$2")
design=$files/assembly-inspect.mitcad
"$cli" run "$here/ui-scripts/assembly-inspect.json" --save "$design" > "$UI_OUT/setup.log" 2>&1 || {
  cat "$UI_OUT/setup.log" >&2
  exit 1
}
for layout in floating docked; do
  MITCAD_TEST_STEP_MS=70 MITCAD_TEST_INPUT=$here/ui-scripts/assembly-inspect.mitcad-ui \
    ui_run_app "assembly-inspect-$layout" --ui=qt --no-recovery --no-mcp "--chrome=$layout" --open "$design"
  ui_expect_log 'TestDriver: done' "the Assembly tab's Inspect group ($layout)"
  ui_expect_no_log '^TestDriver: FAIL' "no failed driver assertion ($layout)"
done
[ "$UI_FAILURES" = 0 ] || exit 1
