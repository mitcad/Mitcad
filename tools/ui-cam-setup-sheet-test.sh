#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/cam/MainWindowCam.cpp app/cam/CamSheetPictures.cpp app/browser/BrowserController.cpp
# check-all sources: app/files/MainWindowVersions.cpp core/model/src/document/title_text.rs
# check-all sources: core/model-cam/src/document/cam core/model-cam/src/cam/sheet_version.rs core/model-api/src/cam.rs
# check-all sources: tools/ui-scripts/cam-setup-sheet-inch.mitcad-ui tools/ui-scripts/cam-setup-sheet-inch.json
# check-all sources: tools/ui-scripts/cam-setup-sheet-metric.mitcad-ui tools/ui-scripts/cam-setup-sheet-metric.json
# The setup sheet as the application writes it (mitcad#7224, docs/cam.md
# "Setup sheet"), in two starts:
#   1. an inch design with a part number: Setup Sheet… and the sheet Post
#      Process writes are in inches, without a millimetre but in a tool's
#      name, and name the part and the design's version: the day of the
#      saved file, then, with a change, that it is not saved;
#   2. a metric design without properties: Setup Sheet (All Setups)… in
#      millimetres, without a block of parts.
#
# Runs headless on Xvfb (see ui-test-lib.sh). UI_SHOTS=dir keeps the pages
# (each whole, its pictures in it): tools/ui-cam-setup-sheet-look.sh prints
# them.
# Usage: tools/ui-cam-setup-sheet-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-cam-setup-sheet.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
export MITCAD_CAM_LIBRARY_DIR=$work/cam-library

# run <inch|metric>: the design made by mitcad-cli and its script.
run() {
  "$cli" run "$here/ui-scripts/cam-setup-sheet-$1.json" --save "$work/$1.mitcad" > "$work/cli-$1.log" 2>&1 ||
    { cat "$work/cli-$1.log"; ui_fail "mitcad-cli: the $1 design"; exit 1; }
  export MITCAD_TEST_INPUT=$here/ui-scripts/cam-setup-sheet-$1.mitcad-ui
  ui_start_app --ui=qt --no-mcp --no-recovery --open "$work/$1.mitcad"
  for _ in $(seq 1 400); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "the $1 design's driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'TestDriver: quit' "the $1 design's pages written"
}

# has <page> <text>...: the page has each text as it is.
has() {
  local page=$1 text
  shift
  [ -s "$work/$page" ] || { ui_fail "no page $page"; return; }
  for text in "$@"; do
    grep -qF -- "$text" "$work/$page" || ui_fail "$page does not have: $text"
  done
}

# words <page>: what the page says, a tool's name in millimetres left out.
words() {
  sed -n '/<body>/,$p' "$work/$1" | sed -e 's/<[^>]*>/ /g' -e 's/6 mm flat end mill//g'
}

ui_start_display
run inch
day=$(date -r "$work/inch.mitcad" +%F)
for page in saved.html "posted - setup sheet.html" unsaved.html; do
  has "$page" 'All lengths in inches, feeds in in/min' '<table class="parts">' \
    '<th>Part number</th>' '<td class="text">AB-1042</td>' '<td class="text">Cover plate</td>' \
    '<td class="text">Pump housing</td>' '<td class="text">Drawing office</td>' \
    '<th>Material cut</th>' '<th>Safe Height</th><td>Z 1 in</td>' '6 mm flat end mill' \
    '<td>50 in/min</td><td>10 in/min</td>' 'src="data:image/png;base64,'
  words "$page" | grep -nw 'mm' && ui_fail "$page has millimetres"
  grep -q 'The setup cuts another material' "$work/$page" && ui_fail "$page warns of the same material"
done
has saved.html "<span class=\"version\">Design saved on $day</span>"
has "posted - setup sheet.html" '<span class="this">This program</span>' '<span class="version">'
has unsaved.html '<span class="version">Design not saved</span>'
grep -q 'G20' "$work/posted.ngc" || ui_fail "the program beside the sheet is not in inches"
echo "ok   the inch design's sheets: in inches, with the part and the design's version"

run metric
day=$(date -r "$work/metric.mitcad" +%F)
has metric.html 'All lengths in millimeters, feeds in mm/min' '<th>Safe Height</th><td>Z 25 mm</td>' \
  '<td>1200 mm/min</td><td>250 mm/min</td>' "<span class=\"version\">Design saved on $day</span>"
grep -q '<table class="parts">' "$work/metric.html" && ui_fail "a design without properties has a block of parts"
echo "ok   the metric design's sheet: in millimetres, without a block of parts"
[ -z "${UI_SHOTS:-}" ] || cp "$work"/*.html "$UI_SHOTS"/
ui_finish "UI CAM setup sheet: the program's units, the part, the design's version"
