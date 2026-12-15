#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/sketch/EditTools.cpp app/sketch/SketchOverlay.cpp app/sketch/SketchController.cpp
# check-all sources: app/framework/TestDriver.cpp core/sketch core/solver core/model-api/src/sketch.rs
# check-all sources: tools/ui-scripts/sketch-arc-measures.mitcad-ui tools/ui-scripts/sketch-arc-measures.json
# check-all sources: tools/ui-scripts/sketch-arc-measures-check.json
# An arc's length and sweep with Sketch Dimension (mitcad#4709, GitHub
# mitcad/Mitcad#1600), through the real UI on a design that mitcad-cli
# makes (tools/ui-scripts/sketch-arc-measures.json: arcs of 90, 180 and 270
# degrees, their ends free, and a circle): the right-click menu's Arc
# Length and Arc Angle on one arc, preselected or picked in the tool, each
# previewed and placed driving (one undo step, Undo and Redo) or driven,
# past 180 degrees; the next placement starts from the radius, and a
# circle has no arc measures. mitcad-cli then checks the saved design
# (tools/ui-scripts/sketch-arc-measures-check.json): the values, and edits
# across 180 degrees both ways that the driven ones follow. The steps are
# tools/ui-scripts/sketch-arc-measures.mitcad-ui.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sketch-arc-measures-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-sketch-arc-measures.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/sketch-arc-measures.mitcad-ui
"$cli" run "$here/ui-scripts/sketch-arc-measures.json" --save "$work/arcs.mitcad" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/arcs.mitcad"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'arc measures driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Sketch Dimension preview: arc_length 15.71' 'Arc Length on a preselected arc previews its length along the curve'
ui_expect_log 'Sketch Dimension preview: arc_angle 180.00' 'Arc Angle on a picked arc previews its sweep'
ui_expect_log 'Sketch Dimension preview: arc_angle (270.00)' 'a driven sweep past 180 degrees'
ui_expect_log 'TestDriver: done' 'arc length and arc angle placed, undone and redone'
"$cli" run "$here/ui-scripts/sketch-arc-measures-check.json" --open "$work/arcs.mitcad" || exit 1
ui_finish 'UI sketch arc length and arc angle'
