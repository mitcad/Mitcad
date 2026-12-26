#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# Draft Analysis' refinement and look (mitcad#6673, GitHub
# mitcad/Mitcad#1798) on macOS, through the test driver: the shared steps
# tools/ui-scripts/draft-analysis-refine.mitcad-ui and
# tools/ui-scripts/draft-analysis-look.mitcad-ui (also run by
# tools/ui-draft-analysis-look-test.sh, which says what they check) on the
# stepped part mitcad-cli makes of tools/ui-scripts/draft-analysis-look.json,
# Docked, then the look again Floating on the design saved.
# Usage: tools/ui-macos-draft-analysis-look-test.sh <app> <mitcad-cli> [output directory]
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" -lt 2 ] || [ "$#" -gt 3 ]; then
  echo "usage: $0 <app> <mitcad-cli> [output directory]" >&2
  exit 2
fi
ui_init "$1" "${3:-ui-macos-draft-analysis-look}"
UI_TIMEOUT=180
files=$UI_OUT/files
mkdir -p "$files"
cli=$(cd "$(dirname "$2")" && pwd)/$(basename "$2")
"$cli" run "$here/ui-scripts/draft-analysis-look.json" --save "$files/draft-look.mitcad" > "$UI_OUT/setup.log" 2>&1 || {
  cat "$UI_OUT/setup.log" >&2
  exit 1
}
cat "$here/ui-scripts/draft-analysis-refine.mitcad-ui" "$here/ui-scripts/draft-analysis-look.mitcad-ui" \
  > "$files/docked.mitcad-ui"
cp "$here/ui-scripts/draft-analysis-look.mitcad-ui" "$files/floating.mitcad-ui"
for chrome in docked floating; do
  MITCAD_TEST_WORK=$files MITCAD_TEST_STEP_MS=70 MITCAD_TEST_INPUT=$files/$chrome.mitcad-ui \
    ui_run_app "draft-analysis-look-$chrome" --ui=qt --no-recovery --no-mcp "--chrome=$chrome" \
    --open "$files/draft-look.mitcad"
  ui_expect_log 'TestDriver: done' "the classes, their shade and the bodies' edges ($chrome)"
  ui_expect_no_log '^TestDriver: FAIL' "no failed driver assertion ($chrome)"
done
if grep -q '"deviation": 0.5' "$files/draft-look.mitcad"; then
  echo "ok   the refinement is in the saved file"
else
  ui_fail "no surface deviation in the saved analysis"
fi
[ "$UI_FAILURES" = 0 ] || exit 1
