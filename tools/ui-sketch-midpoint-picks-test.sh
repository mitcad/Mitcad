#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/sketch app/framework/TestDriver.cpp app/framework/TestDriverModel.cpp
# check-all sources: core/sketch core/model-api/src/sketch.rs core/solver tools/cli
# check-all sources: tools/ui-scripts/sketch-midpoint-picks.mitcad-ui tools/ui-scripts/sketch-midpoint-picks.json
# A line's and an arc's midpoint picked in the constraint tools
# (mitcad#3356, GitHub mitcad/Mitcad#1049): the input script
# tools/ui-scripts/sketch-midpoint-picks.mitcad-ui on a design that
# mitcad-cli makes (tools/ui-scripts/sketch-midpoint-picks.json), a line,
# an arc and a second line with no point at their middles. Coincident takes
# the line's midpoint and a point, then the arc's midpoint and a point;
# Horizontal/Vertical a line clicked at its middle as the line (mitcad#3403),
# then a point and a line's midpoint. The model's sketch has
# the constraints with the midpoint ids (c3:mid, c7:mid, c12:mid) and no new
# point; a click on the line away from its middle still picks the line, one
# at its end the end point; Undo takes the last one back. Coincident's
# second pick at a line's middle is its midpoint, after an end point or a
# midpoint, and Midpoint joins two lines' or a line's and an arc's
# midpoints (mitcad#4629, GitHub mitcad/Mitcad#1605). Midpoint takes three
# points, bare and on a line, clicked and selected, and holds the third
# halfway as a Symmetry about it (mitcad#5711, GitHub mitcad/Mitcad#1775).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sketch-midpoint-picks-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
ROOT=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "$ROOT/build/ui-sketch-midpoint-picks.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT
export MITCAD_TEST_WORK=${MITCAD_UI_LOG_DIR:-$WORK}
export MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/sketch-midpoint-picks.mitcad-ui
"$CLI" run "$here/ui-scripts/sketch-midpoint-picks.json" --save "$WORK/midpoint-picks.mitcad" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --chrome=floating --open "$WORK/midpoint-picks.mitcad"
for _ in $(seq 1 1200); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'sketch midpoint picks driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log ' on c3:mid, p8' "Coincident takes the line's midpoint"
ui_expect_log ' on c7:mid, p9' "Coincident takes the arc's midpoint"
ui_expect_log 'Coincident pick c3 refused: it is picked already' 'away from its middle the line is picked'
ui_expect_log 'Coincident pick p1 refused: it is picked already' 'at its end the end point is picked'
ui_expect_log ' on c18' "Horizontal/Vertical takes a line picked at its middle as the line (mitcad#3403)"
ui_expect_log ' on p13, c12:mid' "Horizontal/Vertical takes a line's midpoint after a point"
ui_expect_log ' on p19, c24:mid' "Coincident takes a line's midpoint after an end point (mitcad#4629)"
ui_expect_log ' on c27:mid, c30:mid' "Coincident joins two lines' midpoints (mitcad#4629)"
ui_expect_log ' on p31, c3' "Coincident takes the line away from its middle after a point"
ui_expect_log 'Dragged p26 to ' "the joined midpoints follow a drag"
ui_expect_log ' on c34, c37' "Midpoint joins two lines' midpoints (mitcad#4629)"
ui_expect_log ' on c40, c7' "Midpoint joins a line's and an arc's midpoints (mitcad#4629)"
ui_expect_log ' on p41, p42, p43' "Midpoint holds a third point at the middle of two bare points (mitcad#5711)"
ui_expect_log 'Midpoint pick c46 refused: pick a third point' 'Midpoint refuses a curve as the third of three points'
ui_expect_log ' on p44, p45, p47' "Midpoint holds a point on a line at the middle of its ends"
ui_expect_log 'Midpoint held p50 at the middle of p48 and p49' 'Midpoint on three selected points holds the middle one'
ui_expect_log 'Dragged p49 to ' 'the middle point follows a drag'
ui_expect_log 'TestDriver: done' 'the midpoint picks, the model checks and the undo ran'
ui_finish 'UI sketch midpoint picks in the constraint tools'
