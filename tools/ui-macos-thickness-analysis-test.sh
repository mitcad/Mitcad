#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# Thickness Analysis (mitcad#2639) on macOS, through the test driver: the
# shared steps tools/ui-scripts/thickness-analysis.mitcad-ui (also run by
# tools/ui-thickness-analysis-test.sh and
# tools/ui-windows-thickness-analysis-test.ps1) on the plate with a boss
# mitcad-cli makes of tools/ui-scripts/thickness-analysis.json. Inspect >
# Thickness Analysis colors the faces from the thinnest wall, 2 mm, to the
# thickest, 40 mm; its own limits of 2.5 and 4 mm mark the walls under and
# over them; OK keeps it as Thickness1, which is hidden, shown, edited, saved
# (checked in the file here), deleted and undone.
# Usage: tools/ui-macos-thickness-analysis-test.sh <app> <mitcad-cli> [output directory]
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" -lt 2 ] || [ "$#" -gt 3 ]; then
  echo "usage: $0 <app> <mitcad-cli> [output directory]" >&2
  exit 2
fi
ui_init "$1" "${3:-ui-macos-thickness-analysis}"
UI_TIMEOUT=300
files=$UI_OUT/files
mkdir -p "$files"
cli=$(cd "$(dirname "$2")" && pwd)/$(basename "$2")
"$cli" run "$here/ui-scripts/thickness-analysis.json" --save "$files/thickness-analysis-part.mitcad" > "$UI_OUT/setup.log" 2>&1 || {
  cat "$UI_OUT/setup.log" >&2
  exit 1
}
MITCAD_TEST_WORK=$files MITCAD_TEST_STEP_MS=70 \
  MITCAD_TEST_INPUT=$here/ui-scripts/thickness-analysis.mitcad-ui \
  ui_run_app thickness-analysis --ui=qt --no-recovery --no-mcp --open "$files/thickness-analysis-part.mitcad"
ui_expect_log 'Inspect Thickness Analysis: thinnest 2\.000 mm on Body1, thickest 40\.000 mm on Body1' 'the thinnest and the thickest wall'
ui_expect_log 'over 4 mm: ' 'the walls over a maximum of 4 mm'
ui_expect_log 'Kept Thickness Analysis as Thickness1' 'kept in the document'
ui_expect_log 'Deleted analysis Thickness1' 'deleted from its context menu'
ui_expect_log 'TestDriver: done' 'Thickness Analysis through the UI'
ui_expect_no_log '^TestDriver: FAIL' 'no failed driver assertion'
if grep -q '"type": "thickness"' "$files/thickness-analysis-part.mitcad" && grep -q '"name": "Thickness1"' "$files/thickness-analysis-part.mitcad"; then
  echo "ok   the analysis is in the saved file"
else
  ui_fail "no Thickness1 thickness analysis in the saved file"
fi
[ "$UI_FAILURES" = 0 ] || exit 1
