#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# Accessibility Analysis (mitcad#2638) on macOS, through the test driver:
# the shared steps tools/ui-scripts/accessibility-analysis.mitcad-ui (also
# run by tools/ui-accessibility-analysis-test.sh and
# tools/ui-windows-accessibility-analysis-test.ps1) on the block with a
# pocket cut from its bottom that mitcad-cli makes of
# tools/ui-scripts/accessibility-analysis.json. Inspect > Accessibility
# Analysis from +Z, from -Z, with a 5 mm tool and from the XY plane; the
# result rows paint and show their faces; OK keeps it as Accessibility1,
# computed again when the pocket's parameter changes, hidden, shown, edited,
# saved (checked in the file here), deleted and undone.
# Usage: tools/ui-macos-accessibility-analysis-test.sh <app> <mitcad-cli> [output directory]
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" -lt 2 ] || [ "$#" -gt 3 ]; then
  echo "usage: $0 <app> <mitcad-cli> [output directory]" >&2
  exit 2
fi
ui_init "$1" "${3:-ui-macos-accessibility-analysis}"
UI_TIMEOUT=300
files=$UI_OUT/files
mkdir -p "$files"
cli=$(cd "$(dirname "$2")" && pwd)/$(basename "$2")
"$cli" run "$here/ui-scripts/accessibility-analysis.json" --save "$files/pocket-block.mitcad" > "$UI_OUT/setup.log" 2>&1 || {
  cat "$UI_OUT/setup.log" >&2
  exit 1
}
MITCAD_TEST_WORK=$files MITCAD_TEST_STEP_MS=70 \
  MITCAD_TEST_INPUT=$here/ui-scripts/accessibility-analysis.mitcad-ui \
  ui_run_app accessibility-analysis --ui=qt --no-recovery --no-mcp --open "$files/pocket-block.mitcad"
ui_expect_log 'Inspect Accessibility Analysis: direction \(0, 0, 1\), tool radius 0 mm' 'from +Z by a ray'
ui_expect_log 'tool radius 5 mm, 0 obstacle\(s\): Body1 accessible 4400\.0 mm\^2' 'a 5 mm tool'
ui_expect_log 'Panel Accessibility Analysis result Partly accessible hovered: 5 places' 'a row paints its faces'
ui_expect_log 'Accessibility Analysis: shows box:' 'a row shows its faces'
ui_expect_log 'Kept Accessibility Analysis as Accessibility1' 'kept in the document'
ui_expect_log 'partly 1600\.0 mm\^2 \(22\.2 %\)' 'computed again after the parameter changed'
ui_expect_log 'Deleted analysis Accessibility1' 'deleted from its context menu'
ui_expect_log 'TestDriver: done' 'Accessibility Analysis through the UI'
ui_expect_no_log '^TestDriver: FAIL' 'no failed driver assertion'
if grep -q '"type": "accessibility"' "$files/pocket-block.mitcad" &&
  grep -q '"name": "Accessibility1"' "$files/pocket-block.mitcad"; then
  echo "ok   the analysis is in the saved file"
else
  ui_fail "no Accessibility1 accessibility analysis in the saved file"
fi
[ "$UI_FAILURES" = 0 ] || exit 1
