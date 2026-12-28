#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# Manufacturing Check (mitcad#7292) on macOS, through the test driver: the
# shared steps tools/ui-scripts/manufacturing-check.mitcad-ui (also run by
# tools/ui-manufacturing-check-test.sh and
# tools/ui-windows-manufacturing-check-test.ps1) on the three components
# mitcad-cli makes of tools/ui-scripts/manufacturing-check.json: a finding
# pointed at and clicked, a method chosen in the panel and seen in the Bill
# of Materials, a limit changed and brought back, an edit that cures the
# finding, and the check kept and opened again.
# Usage: tools/ui-macos-manufacturing-check-test.sh <app> <mitcad-cli> [output directory]
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" -lt 2 ] || [ "$#" -gt 3 ]; then
  echo "usage: $0 <app> <mitcad-cli> [output directory]" >&2
  exit 2
fi
ui_init "$1" "${3:-ui-macos-manufacturing-check}"
UI_TIMEOUT=300
files=$UI_OUT/files
mkdir -p "$files"
cli=$(cd "$(dirname "$2")" && pwd)/$(basename "$2")
design=$files/manufacturing-check.mitcad
"$cli" run "$here/ui-scripts/manufacturing-check.json" --save "$design" > "$UI_OUT/setup.log" 2>&1 || {
  cat "$UI_OUT/setup.log" >&2
  exit 1
}
MITCAD_TEST_WORK=$files MITCAD_TEST_STEP_MS=70 \
  MITCAD_TEST_INPUT=$here/ui-scripts/manufacturing-check.mitcad-ui \
  ui_run_app manufacturing-check --ui=qt --no-recovery --no-mcp --open "$design"
ui_expect_log 'Manufacturing method of Block chosen: Milling' 'a method chosen in the panel'
ui_expect_log 'Kept Manufacturing Check as Manufacturing1' 'the check kept'
ui_expect_log 'TestDriver: done' 'the check, its findings, a limit, an edit and the kept check'
ui_expect_no_log '^TestDriver: FAIL' 'no failed driver assertion'
if grep -q '"type": "manufacturing"' "$design" && grep -q '"name": "Manufacturing1"' "$design"; then
  echo "ok   the check is in the saved file"
else
  ui_fail "no manufacturing check in the saved file"
fi
[ "$UI_FAILURES" = 0 ] || exit 1
