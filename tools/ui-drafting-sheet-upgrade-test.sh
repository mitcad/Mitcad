#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/TestDriver.cpp app/framework/TestDriverSketch.cpp tools/cli
# check-all sources: core/model/src/drawing core/model-leaves/src/drawing core/model/src/file core/model-leaves/src/file core/model-drawing/src
# check-all sources: tools/ui-scripts/drafting-sheet-upgrade.mitcad-ui tools/ui-scripts/drafting-sheet-upgrade.json
# check-all sources: tools/ui-image-stats.py
# A sheet of before looks the same after the upgrade (mitcad#4734) through
# the real UI, the shared input script
# tools/ui-scripts/drafting-sheet-upgrade.mitcad-ui (also run by
# tools/ui-windows-drafting-sheet-upgrade-test.ps1 and
# tools/ui-macos-drafting-sheet-upgrade-test.sh): mitcad-cli makes Drawing1
# with two blank A3 sheets, a thick line and a dashed arc drawn now on
# Sheet2 (tools/ui-scripts/drafting-sheet-upgrade.json); this script writes
# the same into Sheet1 as a design of before kept them (the sheet's
# `sketch`: lines and arcs were a sheet's only items of its own). The app
# opens the design, which moves them into the paper space; the steps take
# both sheets' pictures and check in each the line's and the arc's ink
# where they lie (expect-sheet-ink), and this script compares the two
# pictures, which must be the same.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-drafting-sheet-upgrade-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-drafting-sheet-upgrade.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
"$cli" run "$here/ui-scripts/drafting-sheet-upgrade.json" --save "$work/now.mitcad" || exit 1
# Sheet1 as a design of before kept its items: the sheet's `sketch`,
# written after its name (the first sheet named Sheet1 in the file).
python3 -I - "$work/now.mitcad" "$work/before.mitcad" << 'EOF' || exit 1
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
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/drafting-sheet-upgrade.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/before.mitcad"
for _ in $(seq 1 600); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'sheet upgrade driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Drawing opened: D1 Drawing1, sheet 1 of 2' 'the design of before opened'
ui_expect_log 'TestDriver: sheet ink sheet-upgraded.png: ' "the upgraded sheet's line and arc drawn where they lie"
ui_expect_log 'TestDriver: sheet ink sheet-now.png: ' 'the line and the arc drawn now where they lie'
ui_expect_log 'TestDriver: done' 'both sheets drawn and their pictures taken'
# The two pictures: the same size, and no pixel apart by more than a
# rounding of the antialiasing.
for picture in sheet-upgraded.png sheet-now.png; do
  [ -s "$work/$picture" ] || ui_fail "no picture $picture"
done
stats=$(python3 -I "$here/ui-image-stats.py" --png-changed "$work/sheet-upgraded.png" "$work/sheet-now.png" \
  0 0 100000 100000) || ui_fail "the two sheets' pictures could not be compared (of other sizes?): $stats"
changed=$(printf '%s' "$stats" | sed -n 's/.*"changed": \([0-9]*\).*/\1/p')
[ -n "$changed" ] || ui_fail "no comparison of the two sheets' pictures: $stats"
[ "$changed" = 0 ] || ui_fail "the sheet of before looks otherwise than the one drawn now: $changed pixels differ"
echo 'ok   the sheet of before looks the same as the one drawn now'
ui_finish 'UI drafting sheet of before upgraded, looking the same'
