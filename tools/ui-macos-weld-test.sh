#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# Weld (mitcad#2644) on macOS, through the test driver: the shared steps
# tools/ui-scripts/weld.mitcad-ui (also run by tools/ui-weld-test.sh and
# tools/ui-windows-weld-test.ps1) on the tee mitcad-cli makes of
# tools/ui-scripts/weld.json. A fillet weld between its plates made through
# the Weld panel, its bead a body of its own; the Welds list's row and
# total; the weld made intermittent by editing it.
# Usage: tools/ui-macos-weld-test.sh <app> <mitcad-cli> [output directory]
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" -lt 2 ] || [ "$#" -gt 3 ]; then
  echo "usage: $0 <app> <mitcad-cli> [output directory]" >&2
  exit 2
fi
ui_init "$1" "${3:-ui-macos-weld}"
UI_TIMEOUT=300
files=$UI_OUT/files
mkdir -p "$files"
cli=$(cd "$(dirname "$2")" && pwd)/$(basename "$2")
"$cli" run "$here/ui-scripts/weld.json" --save "$files/weld.mitcad" > "$UI_OUT/setup.log" 2>&1 || {
  cat "$UI_OUT/setup.log" >&2
  exit 1
}
MITCAD_TEST_WORK=$files MITCAD_TEST_STEP_MS=70 \
  MITCAD_TEST_INPUT=$here/ui-scripts/weld.mitcad-ui \
  ui_run_app weld --ui=qt --no-recovery --no-mcp --open "$files/weld.mitcad"
ui_expect_log 'Added weld \(Fillet\)' 'the weld made through the panel'
ui_expect_log 'Welds row: Weld1: Fillet, Solid, 5\.0 mm, 2 weld\(s\), 200\.0 mm, 0\.020 kg' 'the Welds list'
ui_expect_log 'Edited F3' 'the weld edited to intermittent'
ui_expect_log 'TestDriver: done' 'Weld through the UI'
ui_expect_no_log '^TestDriver: FAIL' 'no failed driver assertion'
[ "$UI_FAILURES" = 0 ] || exit 1
