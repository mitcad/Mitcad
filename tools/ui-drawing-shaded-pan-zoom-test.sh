#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings/DrawingSheetView.cpp app/drawings/DrawingSheetView.hpp app/drawings/DrawingWorkspace.cpp
# check-all sources: app/framework/TestDriverSketch.cpp app/framework/TestDriverViewCamera.cpp app/view/SpaceMouseSheet.hpp
# check-all sources: tools/ui-scripts/drawing-shaded-pan-zoom.mitcad-ui tools/ui-scripts/drawing-shaded-pan-zoom.json
# Panning and zooming a sheet of shaded views (mitcad#3390, GitHub
# mitcad/Mitcad#1128) through the real UI and the test driver's input, the
# shared input script tools/ui-scripts/drawing-shaded-pan-zoom.mitcad-ui:
# a drag with the middle button, wheel bursts and a 3D mouse's push and
# pull each paint the sheet's shaded views once, after the motion, not at
# every step (the sheet's paint log); a view's Shaded turned off still
# paints the sheet again. Run on the design mitcad-cli makes
# (tools/ui-scripts/drawing-shaded-pan-zoom.json: an A3 sheet of four
# shaded views with hidden and tangent edges) at a device pixel ratio of 1
# and of 1.5, and, when the private test files have it
# (MITCAD_MITCAD_REPORTED, github-1128, the archive and the design in it
# found by their content ids), on the reported design (an A4 sheet of four
# such views).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-drawing-shaded-pan-zoom-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
# A screen large enough for the window at a scale of 1.5.
export UI_SCREEN_WIDTH=2400 UI_SCREEN_HEIGHT=1500
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-drawing-shaded-pan-zoom.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100 MITCAD_TEST_DRAG_STEPS=24
export MITCAD_TEST_INPUT=$here/ui-scripts/drawing-shaded-pan-zoom.mitcad-ui
"$cli" run "$here/ui-scripts/drawing-shaded-pan-zoom.json" --save "$work/shaded.mitcad" || exit 1
ui_start_display

# content_id file: the first 8 hex digits of its SHA-256.
content_id() {
  sha256sum "$1" | cut -c1-8
}

# run_design what file sheet-x sheet-y pan-x pan-y: the input script on the
# design (a copy of it), the sheet's middle and where the pan takes it in
# sheet millimetres.
run_design() {
  local what=$1 file=$2
  export SHEET_X=$3 SHEET_Y=$4 PAN_X=$5 PAN_Y=$6
  cp "$file" "$work/run.mitcad"
  ui_start_app --ui=qt --no-mcp --open "$work/run.mitcad"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "drawing pan and zoom driver timed out ($what)"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'Drawing sheet painted (motion ended): ' "$what: the sheet painted once after each motion"
  ui_expect_log 'TestDriver: done' "$what: the script ran to its end"
  ui_stop_app
}

run_design "the made design" "$work/shaded.mitcad" 210 148 250 170
QT_SCALE_FACTOR=1.5 run_design "the made design at a scale of 1.5" "$work/shaded.mitcad" 210 148 250 170

archive=""
for candidate in "${MITCAD_MITCAD_REPORTED:-/nonexistent}"/github-1128/*.zip; do
  [ -f "$candidate" ] && [ "$(content_id "$candidate")" = 0975ad8d ] && { archive=$candidate; break; }
done
if [ -n "$archive" ]; then
  mkdir -p "$work/reported"
  (cd "$work/reported" && cmake -E tar xf "$archive") || ui_fail "the reported archive was not unpacked"
  reported=""
  while IFS= read -r candidate; do
    [ "$(content_id "$candidate")" = 25ecf7e0 ] && { reported=$candidate; break; }
  done < <(find "$work/reported" -name '*.mitcad' | sort)
  [ -n "$reported" ] || ui_fail "the reported archive holds no design 25ecf7e0"
  run_design "the reported design" "$reported" 148 105 178 120
else
  echo "skip the reported design of the private test files (MITCAD_MITCAD_REPORTED/github-1128)"
fi
ui_finish 'UI drawing shaded pan and zoom'
