#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/TestDriver.cpp app/framework/TestDriverSketch.cpp tools/cli
# check-all sources: core/model/src/drawing core/model-leaves/src/drawing core/model/src/file core/model-leaves/src/file core/model-drawing/src
# check-all sources: tools/ui-scripts/drafting-sheet-upgrade.mitcad-ui tools/ui-scripts/drafting-sheet-upgrade.json
# check-all sources: tools/ui-image-stats.py
# A sheet of before looks the same after the upgrade (mitcad#4734): the
# shared input script tools/ui-scripts/drafting-sheet-upgrade.mitcad-ui of
# tools/ui-drafting-sheet-upgrade-test.sh in the Qt frontend, on the same
# design (Sheet1's line and arc written as a design of before kept them,
# Sheet2's drawn now); both sheets' pictures show the line's and the arc's
# ink where they lie and are the same.
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" != 3 ]; then
  echo 'usage: ui-macos-drafting-sheet-upgrade-test.sh <app> <cli> <output>' >&2
  exit 2
fi
ui_init "$1" "$3"
cli=$2
UI_TIMEOUT=180
export MITCAD_TEST_WORK=$UI_OUT/files
mkdir -p "$MITCAD_TEST_WORK"
rm -f "$MITCAD_TEST_WORK/sheet-upgraded.png" "$MITCAD_TEST_WORK/sheet-now.png"
"$cli" run "$here/ui-scripts/drafting-sheet-upgrade.json" --save "$MITCAD_TEST_WORK/now.mitcad" || exit 1
# Sheet1 as a design of before kept its items: the sheet's `sketch`,
# written after its name (the first sheet named Sheet1 in the file).
python3 -I - "$MITCAD_TEST_WORK/now.mitcad" "$MITCAD_TEST_WORK/before.mitcad" << 'EOF' || exit 1
import re
import sys

text = open(sys.argv[1], encoding="utf-8").read()
sketch = ('"sketch": ['
          '{"type": "line", "id": 1, "from": [20.0, 20.0], "to": [60.0, 20.0], "pen": "thick"}, '
          '{"type": "arc", "id": 2, "center": [65.0, 110.0], "radius": 10.0, "start": 0.0, '
          '"end": 1.5707963267948966, "pen": "hidden"}],')
first = re.compile(r'("name":\s*"Sheet1",)')
if not first.search(text):
    sys.exit("no sheet named Sheet1 in the design file")
with open(sys.argv[2], "w", encoding="utf-8") as out:
    out.write(first.sub(lambda m: m.group(1) + " " + sketch, text, count=1))
EOF
MITCAD_TEST_INPUT=$here/ui-scripts/drafting-sheet-upgrade.mitcad-ui \
  ui_run_app drafting-sheet-upgrade --ui=qt --no-recovery --no-mcp --open "$MITCAD_TEST_WORK/before.mitcad"
ui_expect_log '^Drawing opened: D1 Drawing1, sheet 1 of 2' 'the design of before opened'
ui_expect_log '^TestDriver: sheet ink sheet-upgraded[.]png: ' "the upgraded sheet's line and arc drawn where they lie"
ui_expect_log '^TestDriver: sheet ink sheet-now[.]png: ' 'the line and the arc drawn now where they lie'
ui_expect_log '^TestDriver: done' 'both sheets drawn and their pictures taken'
ui_expect_no_log 'TestDriver: FAIL' 'no failed sheet upgrade assertion'
# The two pictures: the same size, and no pixel apart by more than a
# rounding of the antialiasing.
if [ -s "$MITCAD_TEST_WORK/sheet-upgraded.png" ] && [ -s "$MITCAD_TEST_WORK/sheet-now.png" ]; then
  if stats=$(python3 -I "$UI_STATS" --png-changed "$MITCAD_TEST_WORK/sheet-upgraded.png" \
    "$MITCAD_TEST_WORK/sheet-now.png" 0 0 100000 100000); then
    changed=$(printf '%s' "$stats" | sed -n 's/.*"changed": \([0-9]*\).*/\1/p')
    if [ "$changed" = 0 ]; then
      ui_pass 'the sheet of before looks the same as the one drawn now'
    else
      ui_fail "the sheet of before looks otherwise than the one drawn now: ${changed:-?} pixels differ ($stats)"
    fi
  else
    ui_fail "the two sheets' pictures could not be compared (of other sizes?)"
  fi
else
  ui_fail "the two sheets' pictures were not taken"
fi
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt drafting sheet of before upgraded, looking the same'
