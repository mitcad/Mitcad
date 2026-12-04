#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# Check Geometry (mitcad#3113) on macOS, through the test driver: the
# shared steps tools/ui-scripts/check-geometry.mitcad-ui (also run by
# tools/ui-check-geometry-test.sh and tools/ui-windows-check-geometry-test.ps1)
# on the open box mitcad-cli makes of tools/ui-scripts/check-geometry.json.
# Inspect > Check Geometry on the surface body finds its opening; its row
# paints and frames the free edges; Escape keeps nothing; Surface > Patch
# closes the opening; the check then finds nothing on the solid.
# Usage: tools/ui-macos-check-geometry-test.sh <app> <mitcad-cli> [output directory]
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" -lt 2 ] || [ "$#" -gt 3 ]; then
  echo "usage: $0 <app> <mitcad-cli> [output directory]" >&2
  exit 2
fi
ui_init "$1" "${3:-ui-macos-check-geometry}"
UI_TIMEOUT=300
files=$UI_OUT/files
mkdir -p "$files"
cli=$(cd "$(dirname "$2")" && pwd)/$(basename "$2")
"$cli" run "$here/ui-scripts/check-geometry.json" --save "$files/open-box.mitcad" > "$UI_OUT/setup.log" 2>&1 || {
  cat "$UI_OUT/setup.log" >&2
  exit 1
}
MITCAD_TEST_WORK=$files MITCAD_TEST_STEP_MS=70 MITCAD_LOG_PICKS=1 \
  MITCAD_TEST_INPUT=$here/ui-scripts/check-geometry.mitcad-ui \
  ui_run_app check-geometry --ui=qt --no-recovery --no-mcp --open "$files/open-box.mitcad"
ui_expect_log 'Inspect Check Geometry: invalid 0, opening 1, warning 0; Body1 surface: opening 1' 'the surface body: its opening, nothing invalid'
ui_expect_log 'Check Geometry: shows box:' 'the opening framed when clicked'
ui_expect_log 'Command Check Geometry cancelled' 'closed, nothing kept'
ui_expect_log 'Inspect Check Geometry: invalid 0, opening 0, warning 0; Body1 solid: none' 'the closed box: nothing found'
ui_expect_log 'TestDriver: done' 'Check Geometry through the UI'
ui_expect_no_log '^TestDriver: FAIL' 'no failed driver assertion'
[ "$UI_FAILURES" = 0 ] || exit 1
