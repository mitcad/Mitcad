#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/sketch/BodyReferenceConstruction.cpp app/sketch/BodyReferenceConstruction.hpp
# check-all sources: app/sketch/SketchController.cpp app/sketch/SketchController.hpp app/sketch/DrawTools.cpp
# check-all sources: app/sketch/EditTools.cpp app/sketch/SketchPalette.cpp app/sketch/SketchPalette.hpp
# check-all sources: app/sketch/SketchPreferences.cpp app/sketch/SketchPreferences.hpp app/view/ViewController.cpp
# check-all sources: app/framework/WrappedCheckText.hpp app/commands/SketchCommands.cpp
# check-all sources: app/framework/TestDriver.cpp tools/cli
# check-all sources: tools/ui-scripts/sketch-body-reference-construction.mitcad-ui
# check-all sources: tools/ui-scripts/sketch-body-reference-construction-restart.mitcad-ui
# check-all sources: tools/ui-scripts/sketch-body-snaps.json
# Project Body References as Construction (mitcad#5897, GitHub
# mitcad/Mitcad#1834) through the real UI, in the Floating and the Docked
# layout, two starts of MitCad each sharing the test's settings folder, on
# new copies of the design tools/ui-scripts/sketch-body-snaps.json makes (a
# 60 x 40 x 20 block, Sketch2 on its top face, empty):
#   1. sketch-body-reference-construction.mitcad-ui: Project's settings as
#      the commenter has them (the face's edges not projected, Geometry
#      Type Construction); off by default, a snap to a body edge projects
#      a normal curve that splits a control rectangle across the face's
#      edge (three profiles; two without it, the contour and the rest of
#      the face);
#      checked on the palette and shown in Preferences › Sketch, the
#      reverse; on, a repeated snap lands on the normal projected curve
#      already there (no second projection), a new one is construction
#      geometry (the flag set, still two profiles), held and linked, and a
#      repeated snap lands on it; a midpoint, a corner away from the sketch
#      origin (a point), Point, Sketch Dimension and Parallel on edges off
#      the sketch's axes; one undo step each.
#   2. sketch-body-reference-construction-restart.mitcad-ui, a new MitCad:
#      both saved values as they were; cleared in Preferences, a snap gets
#      a normal curve whatever Project's type; an edge projected by
#      Project as construction takes a snap (no second projection); with Add constraints
#      while drawing off, nothing is projected.
# In both layouts the box's text wraps within the palette and no palette
# row is cut.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sketch-body-reference-construction-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-sketch-body-reference-construction.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
# Project the Face's Edges into a Sketch on a Face as a fresh installation
# has it (on), as tools/ui-sketch-project-settings-test.sh does.
export MITCAD_SKETCH_PROJECT_FACE=1
ui_start_display

# run <layout> <script>: one MitCad with the script on a new copy of the
# fixture.
run() {
  local layout=$1 script=$2
  export MITCAD_TEST_INPUT=$here/ui-scripts/$script.mitcad-ui
  "$cli" run "$here/ui-scripts/sketch-body-snaps.json" --save "$work/$layout-$script.mitcad" || exit 1
  ui_start_app --ui=qt --no-mcp "--chrome=$layout" --open "$work/$layout-$script.mitcad"
  for _ in $(seq 1 1500); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$layout, $script: the driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; ui_fail "$layout, $script: MitCad failed"; exit 1; }
  UI_RUNNER=""
}

# whole <layout>: no palette row cut (the box's text wraps).
whole() {
  local cut
  cut=$(grep '^Palette rows cut: ' "$UI_LOG" | tail -1)
  case $cut in
    'Palette rows cut: none'*) ;;
    *) ui_fail "$1: ${cut:-no palette rows logged}" ;;
  esac
  echo "ok   $1: no palette row cut"
  # Nor an empty line under the text: the row is as high as the higher of
  # its box and its text.
  local row
  row=$(grep '^Palette body references row ' "$UI_LOG" | tail -1)
  [[ $row =~ row\ ([0-9]+)\ px\ high,\ its\ box\ ([0-9]+)\ px,\ its\ text\ ([0-9]+)\ px$ ]] ||
    ui_fail "$1: ${row:-no row of the body references logged}"
  [ "${BASH_REMATCH[1]}" -eq $((BASH_REMATCH[2] > BASH_REMATCH[3] ? BASH_REMATCH[2] : BASH_REMATCH[3])) ] ||
    ui_fail "$1: the row is higher or lower than what it holds: $row"
  echo "ok   $1: no empty line in the row"
}

for layout in floating docked; do
  ui_layout_pass "$layout" || continue
  echo "=== Project Body References as Construction, $layout"
  run "$layout" sketch-body-reference-construction
  ui_expect_log 'Palette: Project Body References as Construction checked' "$layout: checked on the palette"
  ui_expect_log 'Preferences: project body references as construction off' \
    "$layout: cleared in Preferences, the palette follows"
  ui_expect_log ' as construction geometry' "$layout: a snapped body edge projected as construction geometry"
  ui_expect_log ', the projected edge E{' "$layout: a drawn point held on the projected edge"
  ui_expect_log 'TestDriver: done' "$layout: off a normal projection, on construction geometry, each case held"
  whole "$layout"

  echo "=== Project Body References as Construction after a restart, $layout"
  run "$layout" sketch-body-reference-construction-restart
  ui_expect_log 'Projected 1 item(s) as construction geometry' "$layout: Project keeps its own Geometry Type"
  ui_expect_log 'TestDriver: done' "$layout: both saved values kept, each applied on its own"
  whole "$layout"
done
ui_finish 'UI sketch body references as construction'
