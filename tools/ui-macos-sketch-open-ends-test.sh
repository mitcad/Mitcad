#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/sketch/SketchOverlay.cpp app/sketch/SketchOverlay.hpp app/sketch/SketchPalette.cpp
# check-all sources: app/sketch/SketchPalette.hpp app/sketch/SketchController.cpp app/sketch/SketchController.hpp
# check-all sources: app/sketch/SketchModel.cpp app/sketch/SketchModel.hpp app/framework/Theme.cpp
# check-all sources: app/sketch/SketchPreferences.cpp app/sketch/SketchPreferences.hpp
# check-all sources: app/framework/Theme.hpp core/sketch/src/regions.rs core/model-api/src/sketch.rs tools/cli
# check-all sources: tools/ui-scripts/sketch-open-ends.mitcad-ui tools/ui-scripts/sketch-open-ends.json
# check-all sources: tools/ui-scripts/sketch-open-ends-small-window.mitcad-ui
# The Sketch Palette's Show Open Ends (mitcad#5753, mitcad#5875) in the Qt
# frontend on macOS, on a design that mitcad-cli makes
# (tools/ui-scripts/sketch-open-ends.json: a slot with a missed join and two
# lines on their own). In the Floating and the Docked layout: the shared
# steps tools/ui-scripts/sketch-open-ends.mitcad-ui (unchecked as the edit
# starts; checked, six open ends marked and counted; the line's end dragged
# onto the arc's, four; Undo six, Redo four; the marks on a light and a dark
# background; kept in the next edit, checked and unchecked, and left checked,
# mitcad#6296), the box (Open Ends) on a row of its own
# between Profiles and Above Sketch with no palette row cut; then
# tools/ui-scripts/sketch-open-ends-small-window.mitcad-ui: still checked
# after the restart, the box and "Open ends: 6" whole in a 1024 x 768 window;
# left unchecked for the next layout's start. As
# tools/ui-sketch-open-ends-test.sh (Linux) and
# tools/ui-windows-sketch-open-ends-test.ps1 (Windows).
# Usage: bash tools/ui-macos-sketch-open-ends-test.sh <app> <mitcad-cli> [out directory]
set -u
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=tools/ui-macos-lib.sh
. "$here/ui-macos-lib.sh"
if [ $# -lt 2 ] || [ $# -gt 3 ]; then
  echo "usage: $0 <app> <mitcad-cli> [out directory]" >&2
  exit 2
fi
cli=$2
ui_init "$1" "${3:-ui-macos-sketch-open-ends}"
mkdir -p "$UI_OUT/files"
design=$UI_OUT/files/open-ends.mitcad
"$cli" run "$here/ui-scripts/sketch-open-ends.json" --save "$design" \
  > "$UI_OUT/setup.log" 2>&1 || { cat "$UI_OUT/setup.log" >&2; exit 1; }
UI_TIMEOUT=300

# rows_whole <run>: no palette row cut where the palette logged them last.
rows_whole() {
  local cut
  cut=$(grep '^Palette rows cut: ' "$UI_LOG_FILE" | tail -1)
  case $cut in
    'Palette rows cut: none'*) ui_pass "$1: no palette row cut" ;;
    *) ui_fail "$1: ${cut:-no palette rows logged}" ;;
  esac
}

# box_y <object name>: the y of a palette box's last logged place.
box_y() {
  grep -oE "^Palette $1 at -?[0-9]+,-?[0-9]+" "$UI_LOG_FILE" | tail -1 | sed 's/.*,//'
}

# own_row <layout>: Open Ends below Profiles and above Above Sketch (the
# Show section, mitcad#5804).
own_row() {
  local profiles ends above
  profiles=$(box_y paletteProfiles)
  ends=$(box_y paletteOpenEnds)
  above=$(box_y paletteShowAbove)
  if [ -z "$profiles" ] || [ -z "$ends" ] || [ -z "$above" ]; then
    ui_fail "$1: the palette's boxes were not logged"
  elif [ "$profiles" -lt "$ends" ] && [ "$ends" -lt "$above" ]; then
    ui_pass "$1: Open Ends on its row after Profiles (y $ends)"
  else
    ui_fail "$1: Open Ends at y $ends, Profiles at y $profiles, Above Sketch at y $above"
  fi
}

for chrome in floating docked; do
  # The pictures of each layout in a folder of its own.
  export MITCAD_TEST_WORK=$UI_OUT/files/$chrome
  mkdir -p "$MITCAD_TEST_WORK"
  MITCAD_TEST_INPUT=$here/ui-scripts/sketch-open-ends.mitcad-ui \
    ui_run_app "sketch-open-ends-$chrome" --ui=qt --no-recovery --no-mcp --chrome=$chrome --open "$design"
  ui_expect_log '^Show Open Ends on, 6 open ends$' "$chrome: checked, six open ends"
  ui_expect_log '^Sketch Palette open ends: Open ends: 4$' "$chrome: the joined slot leaves four"
  ui_expect_log '^Sketch open ends drawn: 4 on a light background$' "$chrome: the marks on a light background"
  ui_expect_log '^Sketch open ends drawn: 4 on a dark background$' "$chrome: the marks on a dark background"
  ui_expect_log '^Show Open Ends off, 4 open ends$' "$chrome: unchecked again"
  ui_expect_log 'TestDriver: done' "$chrome: Show Open Ends follows edits, Undo and Redo and stays as set in the next edit"
  ui_expect_no_log 'TestDriver: FAIL' "$chrome: all assertions passed"
  ui_expect_no_log 'OCCT view event failed' "$chrome: no view event failed"
  own_row "$chrome"
  rows_whole "$chrome"

  small="$chrome, 1024 x 768"
  MITCAD_TEST_INPUT=$here/ui-scripts/sketch-open-ends-small-window.mitcad-ui \
    ui_run_app "sketch-open-ends-small-window-$chrome" --ui=qt --no-recovery --no-mcp --chrome=$chrome \
    --open "$design"
  ui_expect_log '^Sketch Sketch1 opens with Show open ends on$' "$small: the next start opens with it checked"
  ui_expect_log '^Sketch Palette open ends: Open ends: 6$' "$small: the count beside the box"
  ui_expect_log "TestDriver: widget whole: 'paletteOpenEnds' " "$small: Show Open Ends inside the palette, whole"
  ui_expect_log "TestDriver: widget whole: 'paletteOpenEndsCount' " "$small: its count inside the palette, whole"
  ui_expect_log 'TestDriver: done' "$small: Show Open Ends in a small window"
  ui_expect_no_log 'TestDriver: FAIL' "$small: all assertions passed"
  ui_expect_no_log 'OCCT view event failed' "$small: no view event failed"
  rows_whole "$small"
done
if [ "$UI_FAILURES" -gt 0 ]; then
  echo "FAIL: sketch open ends; evidence in $UI_OUT"
  exit 1
fi
echo "PASS: sketch open ends; evidence in $UI_OUT"
