#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# Tolerance Stack (mitcad#7237) on macOS, through the test driver: the
# shared steps tools/ui-scripts/tolerance-stack.mitcad-ui (also run by
# tools/ui-tolerance-stack-test.sh and
# tools/ui-windows-tolerance-stack-test.ps1) on the shaft and housing
# mitcad-cli makes of tools/ui-scripts/tolerance-stack.json: the gap picked,
# five dimensions, the gap by each method, the table as CSV and printed;
# kept, duplicated and saved (checked in the file here).
# Usage: tools/ui-macos-tolerance-stack-test.sh <app> <mitcad-cli> [output directory]
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" -lt 2 ] || [ "$#" -gt 3 ]; then
  echo "usage: $0 <app> <mitcad-cli> [output directory]" >&2
  exit 2
fi
ui_init "$1" "${3:-ui-macos-tolerance-stack}"
UI_TIMEOUT=300
files=$UI_OUT/files
mkdir -p "$files"
cli=$(cd "$(dirname "$2")" && pwd)/$(basename "$2")
design=$files/tolerance-stack.mitcad
"$cli" run "$here/ui-scripts/tolerance-stack.json" --save "$design" > "$UI_OUT/setup.log" 2>&1 || {
  cat "$UI_OUT/setup.log" >&2
  exit 1
}
# An earlier run's CSV moved away: over a file that exists the save dialog asks.
[ ! -e "$files/tolerance-stack.csv" ] || mv -f -- "$files/tolerance-stack.csv" "$files/tolerance-stack.earlier.csv"
MITCAD_TEST_WORK=$files MITCAD_TEST_STEP_MS=70 \
  MITCAD_TEST_INPUT=$here/ui-scripts/tolerance-stack.mitcad-ui \
  ui_run_app tolerance-stack --ui=qt --no-recovery --no-mcp --no-native-dialogs --open "$design"
ui_expect_log 'nominal 0\.3; model 0\.3 adds up; worst case -0\.1 to 0\.7 fails, under 0\.15, over 0\.1' 'the worst case'
ui_expect_log 'Tolerance stack saved as CSV: tolerance-stack\.csv' 'the table saved as CSV'
ui_expect_log 'Printed tolerance stack: ' 'the table printed'
ui_expect_log 'Kept Tolerance Stack as ToleranceStack1' 'kept in the document'
ui_expect_log 'TestDriver: done' 'Tolerance Stack through the UI'
ui_expect_no_log '^TestDriver: FAIL' 'no failed driver assertion'
if grep -q '"type": "tolerance_stack"' "$design" && grep -q '"name": "ToleranceStack1 (2)"' "$design"; then
  echo "ok   the stack and its copy are in the saved file"
else
  ui_fail "no ToleranceStack1 with its copy in the saved file"
fi
[ "$UI_FAILURES" = 0 ] || exit 1
