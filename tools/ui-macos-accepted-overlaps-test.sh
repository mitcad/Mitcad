#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# Overlaps accepted in the Interference panel (mitcad#7242) on macOS, through
# the test driver: the shared steps
# tools/ui-scripts/accepted-overlaps.mitcad-ui (also run by
# tools/ui-accepted-overlaps-test.sh and
# tools/ui-windows-accepted-overlaps-test.ps1) on the four blocks mitcad-cli
# makes of tools/ui-scripts/accepted-overlaps.json. A pin's overlap accepted
# with a note, listed again as grown once it goes deeper, accepted by wider
# limits; saved (checked in the file here).
# Usage: tools/ui-macos-accepted-overlaps-test.sh <app> <mitcad-cli> [output directory]
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" -lt 2 ] || [ "$#" -gt 3 ]; then
  echo "usage: $0 <app> <mitcad-cli> [output directory]" >&2
  exit 2
fi
ui_init "$1" "${3:-ui-macos-accepted-overlaps}"
UI_TIMEOUT=300
files=$UI_OUT/files
mkdir -p "$files"
cli=$(cd "$(dirname "$2")" && pwd)/$(basename "$2")
design=$files/accepted-overlaps.mitcad
"$cli" run "$here/ui-scripts/accepted-overlaps.json" --save "$design" > "$UI_OUT/setup.log" 2>&1 || {
  cat "$UI_OUT/setup.log" >&2
  exit 1
}
MITCAD_TEST_WORK=$files MITCAD_TEST_STEP_MS=70 \
  MITCAD_TEST_INPUT=$here/ui-scripts/accepted-overlaps.mitcad-ui \
  ui_run_app accepted-overlaps --ui=qt --no-recovery --no-mcp --chrome=floating --open "$design"
ui_expect_log 'TestDriver: done' 'overlaps accepted, grown and no longer accepted'
ui_expect_no_log '^TestDriver: FAIL' 'no failed driver assertion'
if grep -q '"accepted_overlaps"' "$design" && grep -q 'H7/p6 press fit' "$design" &&
  ! grep -q 'Squeezed seal' "$design"; then
  echo "ok   the accepted overlap is in the saved file"
else
  ui_fail "the accepted overlap is not in the saved file as it was left"
fi
[ "$UI_FAILURES" = 0 ] || exit 1
