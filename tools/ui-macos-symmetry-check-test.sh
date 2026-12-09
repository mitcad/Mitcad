#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# Symmetry Check (mitcad#3867) on macOS, through the test driver: the shared
# steps tools/ui-scripts/symmetry-check.mitcad-ui (also run by
# tools/ui-symmetry-check-test.sh and tools/ui-windows-symmetry-check-test.ps1)
# on the 20 mm box centered on the origin mitcad-cli makes of
# tools/ui-scripts/symmetry-check.json. Inspect > Symmetry Check waits for the
# plane; the origin's YZ plane makes every face symmetric and the body
# symmetric within 0.01 mm; OK keeps it as Symmetry1, which is hidden, shown,
# edited, saved (checked in the file here), deleted and undone.
# Usage: tools/ui-macos-symmetry-check-test.sh <app> <mitcad-cli> [output directory]
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" -lt 2 ] || [ "$#" -gt 3 ]; then
  echo "usage: $0 <app> <mitcad-cli> [output directory]" >&2
  exit 2
fi
ui_init "$1" "${3:-ui-macos-symmetry-check}"
UI_TIMEOUT=300
files=$UI_OUT/files
mkdir -p "$files"
cli=$(cd "$(dirname "$2")" && pwd)/$(basename "$2")
"$cli" run "$here/ui-scripts/symmetry-check.json" --save "$files/symmetry-box.mitcad" > "$UI_OUT/setup.log" 2>&1 || {
  cat "$UI_OUT/setup.log" >&2
  exit 1
}
MITCAD_TEST_WORK=$files MITCAD_TEST_STEP_MS=70 \
  MITCAD_TEST_INPUT=$here/ui-scripts/symmetry-check.mitcad-ui \
  ui_run_app symmetry-check --ui=qt --no-recovery --no-mcp --open "$files/symmetry-box.mitcad"
ui_expect_log 'Inspect Symmetry Check: asks: Select the plane of symmetry' 'waits for the plane'
ui_expect_log 'Body1 symmetric 6 face\(s\) 2400\.0 mm\^2 \(100\.0 %\), asymmetric 0 face\(s\) 0\.0 mm\^2 \(0\.0 %\), unique 0 face\(s\) 0\.0 mm\^2 \(0\.0 %\), symmetric within 0\.01 mm' 'every face symmetric within 0.01 mm'
ui_expect_log 'Kept Symmetry Check as Symmetry1' 'kept in the document'
ui_expect_log 'Deleted analysis Symmetry1' 'deleted from its context menu'
ui_expect_log 'TestDriver: done' 'Symmetry Check through the UI'
ui_expect_no_log '^TestDriver: FAIL' 'no failed driver assertion'
if grep -q '"type": "symmetry"' "$files/symmetry-box.mitcad" && grep -q '"name": "Symmetry1"' "$files/symmetry-box.mitcad"; then
  echo "ok   the analysis is in the saved file"
else
  ui_fail "no Symmetry1 symmetry analysis in the saved file"
fi
[ "$UI_FAILURES" = 0 ] || exit 1
