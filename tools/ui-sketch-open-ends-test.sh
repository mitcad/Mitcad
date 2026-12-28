#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/sketch/SketchOverlay.cpp app/sketch/SketchOverlay.hpp app/sketch/SketchPalette.cpp
# check-all sources: app/sketch/SketchPalette.hpp app/sketch/SketchController.cpp app/sketch/SketchController.hpp
# check-all sources: app/sketch/SketchModel.cpp app/sketch/SketchModel.hpp app/framework/Theme.cpp
# check-all sources: app/sketch/SketchPreferences.cpp app/sketch/SketchPreferences.hpp
# check-all sources: app/framework/Theme.hpp core/sketch/src/regions.rs core/model-api/src/sketch.rs tools/cli
# check-all sources: tools/ui-scripts/sketch-open-ends.mitcad-ui tools/ui-scripts/sketch-open-ends.json
# check-all sources: tools/ui-scripts/sketch-open-ends-small-window.mitcad-ui
# The Sketch Palette's Show Open Ends (mitcad#5753, GitHub
# mitcad/Mitcad#1810) through the real UI, on a design that mitcad-cli
# makes (tools/ui-scripts/sketch-open-ends.json: a slot with a missed join
# and two lines on their own). In the Floating and the Docked layout
# (tools/ui-scripts/sketch-open-ends.mitcad-ui): unchecked as the edit
# starts; checked, six open ends marked and "Open ends: 6"; the line's end
# dragged onto the arc's, four; Undo six, Redo four; the marks on a dark
# background; a new edit still checked, with its marks and count (mitcad#6296,
# GitHub mitcad/Mitcad#1893); unchecked, no marks and no count, in the next
# edit too; left checked.
# The box (Open Ends) has a row of its own between Profiles and Above Sketch,
# and no palette row is cut. Then in a 1024 x 768 window (mitcad#5875,
# tools/ui-scripts/sketch-open-ends-small-window.mitcad-ui): still checked
# after the restart, the box and "Open ends: 6" inside the palette and
# whole; left unchecked, which the Docked layout's first start opens with.
# The four starts share one settings profile, untouched at the first.
# tools/ui-macos-sketch-open-ends-test.sh (macOS) and
# tools/ui-windows-sketch-open-ends-test.ps1 (Windows) run the same scripts.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sketch-open-ends-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-sketch-open-ends.XXXXXX")
trap 'ui_cleanup' EXIT
export MITCAD_TEST_WORK=$work
"$cli" run "$here/ui-scripts/sketch-open-ends.json" --save "$work/open-ends.mitcad" || exit 1
ui_start_display

# run <layout> <script>: the script from its start to its end.
run() {
  export MITCAD_TEST_INPUT=$here/ui-scripts/$2
  ui_start_app --ui=qt --no-mcp "--chrome=$1" --open "$work/open-ends.mitcad"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "sketch open ends driver timed out ($1)"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
}

# rows_whole <run>: no palette row cut where the palette logged them last.
rows_whole() {
  local cut
  cut=$(grep '^Palette rows cut: ' "$UI_LOG" | tail -1)
  case $cut in
    'Palette rows cut: none'*) ;;
    *) ui_fail "$1: ${cut:-no palette rows logged}" ;;
  esac
  echo "ok   $1: no palette row cut"
}

# own_row <layout>: Open Ends below Profiles and above Above Sketch (the Show
# section, mitcad#5804), and no palette row cut.
own_row() {
  local profiles ends above
  profiles=$(grep -oE '^Palette paletteProfiles at -?[0-9]+,-?[0-9]+' "$UI_LOG" | tail -1 | sed 's/.*,//')
  ends=$(grep -oE '^Palette paletteOpenEnds at -?[0-9]+,-?[0-9]+' "$UI_LOG" | tail -1 | sed 's/.*,//')
  above=$(grep -oE '^Palette paletteShowAbove at -?[0-9]+,-?[0-9]+' "$UI_LOG" | tail -1 | sed 's/.*,//')
  [ -n "$profiles" ] && [ -n "$ends" ] && [ -n "$above" ] || ui_fail "$1: the palette's boxes were not logged"
  [ "${profiles:-0}" -lt "${ends:-0}" ] && [ "${ends:-0}" -lt "${above:-0}" ] ||
    ui_fail "$1: Open Ends at y $ends, Profiles at y $profiles, Above Sketch at y $above"
  echo "ok   $1: Open Ends on its row after Profiles (y $ends)"
  rows_whole "$1"
}

for layout in floating docked; do
  ui_layout_pass "$layout" || continue
  echo "=== $layout"
  run "$layout" sketch-open-ends.mitcad-ui
  ui_expect_log 'Show Open Ends on, 6 open ends' "$layout: checked, six open ends"
  ui_expect_log 'Sketch Palette open ends: Open ends: 4' "$layout: the joined slot leaves four"
  ui_expect_log 'Sketch open ends drawn: 4 on a light background' "$layout: the marks on a light background"
  ui_expect_log 'Sketch open ends drawn: 4 on a dark background' "$layout: the marks on a dark background"
  ui_expect_log 'Show Open Ends off, 4 open ends' "$layout: unchecked again"
  ui_expect_log 'TestDriver: done' "$layout: Show Open Ends follows edits, Undo and Redo and stays as set in the next edit"
  own_row "$layout"
  echo "=== $layout, a 1024 x 768 window"
  run "$layout" sketch-open-ends-small-window.mitcad-ui
  ui_expect_log 'Sketch Sketch1 opens with Show open ends on' "$layout, 1024 x 768: the next start opens with it checked"
  ui_expect_log 'Sketch Palette open ends: Open ends: 6' "$layout, 1024 x 768: the count beside the box"
  ui_expect_log "TestDriver: widget whole: 'paletteOpenEnds' " "$layout, 1024 x 768: Show Open Ends inside the palette, whole"
  ui_expect_log "TestDriver: widget whole: 'paletteOpenEndsCount' " "$layout, 1024 x 768: its count inside the palette, whole"
  ui_expect_log 'TestDriver: done' "$layout, 1024 x 768: Show Open Ends in a small window"
  rows_whole "$layout, 1024 x 768"
done
ui_finish 'UI sketch open ends'
