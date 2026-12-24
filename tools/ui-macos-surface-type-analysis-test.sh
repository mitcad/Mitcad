#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# Surface Type Analysis (mitcad#5960) on macOS, through the test driver: the
# shared steps tools/ui-scripts/surface-type-analysis.mitcad-ui (also run by
# tools/ui-surface-type-analysis-test.sh and
# tools/ui-windows-surface-type-analysis-test.ps1) on the five primitives
# mitcad-cli makes of tools/ui-scripts/surface-type-analysis.json. Inspect >
# Surface Type Analysis gives each body's classes and the total; OK keeps it
# as SurfaceType1, which is hidden, shown, edited, saved (checked in the
# file here), deleted and undone.
# Usage: tools/ui-macos-surface-type-analysis-test.sh <app> <mitcad-cli> [output directory]
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" -lt 2 ] || [ "$#" -gt 3 ]; then
  echo "usage: $0 <app> <mitcad-cli> [output directory]" >&2
  exit 2
fi
ui_init "$1" "${3:-ui-macos-surface-type-analysis}"
UI_TIMEOUT=300
files=$UI_OUT/files
mkdir -p "$files"
cli=$(cd "$(dirname "$2")" && pwd)/$(basename "$2")
"$cli" run "$here/ui-scripts/surface-type-analysis.json" --save "$files/surface-types.mitcad" > "$UI_OUT/setup.log" 2>&1 || {
  cat "$UI_OUT/setup.log" >&2
  exit 1
}
MITCAD_TEST_WORK=$files MITCAD_TEST_STEP_MS=70 \
  MITCAD_TEST_INPUT=$here/ui-scripts/surface-type-analysis.mitcad-ui \
  ui_run_app surface-type-analysis --ui=qt --no-recovery --no-mcp --open "$files/surface-types.mitcad"
ui_expect_log 'Inspect Surface Type Analysis: Body1 planar 6 face\(s\) 2200\.0 mm\^2' 'the box: six planar faces'
ui_expect_log 'total planar 10 face\(s\) 3192\.7 mm\^2' 'the total of the five bodies'
ui_expect_log 'Kept Surface Type Analysis as SurfaceType1' 'kept in the document'
ui_expect_log 'Deleted analysis SurfaceType1' 'deleted from its context menu'
ui_expect_log 'TestDriver: done' 'Surface Type Analysis through the UI'
ui_expect_no_log '^TestDriver: FAIL' 'no failed driver assertion'
if grep -q '"type": "surface_type"' "$files/surface-types.mitcad" && grep -q '"name": "SurfaceType1"' "$files/surface-types.mitcad"; then
  echo "ok   the analysis is in the saved file"
else
  ui_fail "no SurfaceType1 surface type analysis in the saved file"
fi
[ "$UI_FAILURES" = 0 ] || exit 1
