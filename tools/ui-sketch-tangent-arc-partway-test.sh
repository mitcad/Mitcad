#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/sketch/DrawTools.cpp app/sketch/LineArcs.cpp app/sketch/SketchSnap.cpp
# check-all sources: core/sketch core/model-api/src/sketch.rs core/solver tools/cli
# check-all sources: tools/ui-scripts/sketch-tangent-arc-partway.mitcad-ui tools/ui-scripts/sketch-tangent-arc-partway.json
# Tangent Arc started partway along a curve, with the tool itself
# (mitcad#6025, mitcad#6119), on a design that mitcad-cli makes
# (tools/ui-scripts/sketch-tangent-arc-partway.json): clicked partway along
# a line and a circle, and on a sketch point held on a line, a circle, an
# arc and an ellipse. Each arc is made in one undo step, tangent to the
# clicked curve at its start, which is the clicked point where there is
# one, and the clicked curve is still one curve. At a point where two lines
# cross the arc leaves the line on the side it is drawn to; at a line's end
# it continues the line. At the sketch's origin on a line, where the sketch
# has no point, it starts at the origin's point (mitcad#6135). The steps are
# tools/ui-scripts/sketch-tangent-arc-partway.mitcad-ui.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sketch-tangent-arc-partway-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
# One folder of its own under build/, written again by each run.
work=$root/build/ui-sketch-tangent-arc-partway
mkdir -p "$work"
# Without the design locks of a run stopped while its design was open (mitcad#6030).
ui_clear_design_locks "$work"
trap 'ui_cleanup' EXIT
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/sketch-tangent-arc-partway.mitcad-ui
"$cli" run "$here/ui-scripts/sketch-tangent-arc-partway.json" --save "$work/tangent-arc-partway.mitcad" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/tangent-arc-partway.mitcad"
for _ in $(seq 1 450); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'tangent arc partway driver timed out'; exit 1; }
wait "$UI_RUNNER" || { grep -n "TestDriver\|Tangent Arc\|Added arc\|Sketch command" "$UI_LOG" | tail -40 >&2; exit 1; }
ui_expect_log 'Tangent Arc: leaves c3 partway at p4' 'the arc starts at the point on the line'
ui_expect_log 'TestDriver: done' 'Tangent Arc from partway along a curve and from a point there'
ui_finish 'UI sketch Tangent Arc from partway along a curve'
