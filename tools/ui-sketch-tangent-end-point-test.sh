#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/sketch/EditTools.cpp app/sketch/SketchController.cpp app/sketch/SketchController.hpp
# check-all sources: app/framework/TestDriver.cpp app/framework/TestDriverSketch.cpp core/sketch core/solver tools/cli
# check-all sources: tools/ui-scripts/sketch-tangent-end-point.mitcad-ui tools/ui-scripts/sketch-tangent-end-point.json
# Tangent on a curve's end point and a curve (mitcad#5277, GitHub
# mitcad/Mitcad#1714), through the real UI on a design that mitcad-cli
# makes (tools/ui-scripts/sketch-tangent-end-point.json): the pick pair
# adds the Coincident of the end on the curve and the Tangent of the end's
# own curve with it at that end, as one undo step that one Undo takes back,
# for a line's end and a circle, an arc's end and a circle, a line's end
# and an arc, and a line's end and an ellipse, in both pick orders and from
# a preselection (Shift+T and the Tangent command); an end Coincident holds
# on the circle already gets only the Tangent; a standalone point, a corner
# of two lines and an end with its own curve are refused, each with its
# reason. The steps are tools/ui-scripts/sketch-tangent-end-point.mitcad-ui.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sketch-tangent-end-point-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
# One folder of its own under build/, written again by each run.
work=$root/build/ui-sketch-tangent-end-point
mkdir -p "$work"
# Without the design locks of a run stopped while its design was open (mitcad#6030).
ui_clear_design_locks "$work"
trap 'ui_cleanup' EXIT
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/sketch-tangent-end-point.mitcad-ui
"$cli" run "$here/ui-scripts/sketch-tangent-end-point.json" --save "$work/tangent-end-point.mitcad" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/tangent-end-point.mitcad"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'tangent end point driver timed out'; exit 1; }
wait "$UI_RUNNER" || { grep -n "TestDriver\|Tangent\|Constraint\|Added constraint" "$UI_LOG" | tail -40 >&2; exit 1; }
ui_expect_log 'Added constraint coincident ' 'the end held on the other curve'
ui_expect_log 'Tangent would apply at p' 'the glyph at the picked or hovered end'
ui_expect_log 'Tangent pick ' 'the refused picks say why'
ui_expect_log ' is held on ' 'an end held on the circle already gets only the tangent'
ui_expect_log 'TestDriver: done' 'Tangent on a curve end point and a curve, in one undo step'
ui_finish 'UI sketch Tangent on a curve end point'
