#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/sketch app/framework/TestDriver.cpp app/framework/TestDriverModel.cpp
# check-all sources: core/sketch core/model-api/src/sketch.rs core/solver tools/cli
# check-all sources: tools/ui-scripts/sketch-polygon-segment-snaps.mitcad-ui tools/ui-scripts/sketch-polygon-segment-snaps.json
# Snaps onto the control polygon of a Control Point Spline and the
# constraints on it (mitcad#6573, GitHub mitcad/Mitcad#1920): the input
# script tools/ui-scripts/sketch-polygon-segment-snaps.mitcad-ui on a design
# that mitcad-cli makes (tools/ui-scripts/sketch-polygon-segment-snaps.json).
# A Line ends on a segment and at a segment's middle, held there, and starts
# on a control point, which it shares; a drag of a control point takes them
# along; Remove Point takes the constraints away with the segment and Undo
# brings them back; Coincident takes a control point and a segment with a
# line's end, Midpoint a segment with one, Collinear a segment with a line.
# The segments' other constraints and dimensions are in
# tools/ui-sketch-polygon-segments-test.sh. One layout: the snaps and the
# tools are the same in both.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sketch-polygon-segment-snaps-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-sketch-polygon-segment-snaps.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=${MITCAD_UI_LOG_DIR:-$work}
export MITCAD_TEST_INPUT=$here/ui-scripts/sketch-polygon-segment-snaps.mitcad-ui
"$cli" run "$here/ui-scripts/sketch-polygon-segment-snaps.json" --save "$work/segment-snaps.mitcad" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/segment-snaps.mitcad"
for _ in $(seq 1 450); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'sketch polygon segment snaps driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log ': segment_coincident on c5:p2-p3' "a Line's end is held on a control polygon segment"
ui_expect_log ': segment_midpoint on c5:p2-p3' "a Line's end is held at a segment's middle"
ui_expect_log 'Removed point p2 from c5' 'Remove Point ran on the segment'
ui_expect_log ' on p13, p9' "Coincident takes a control point with a line's end"
ui_expect_log ' on p16, c12:p9-p10' "Coincident takes a segment with a line's end"
ui_expect_log ' on c12:p9-p10, p19' "Midpoint takes a segment with a line's end"
ui_expect_log ' on c12:p10-p11, c24' 'Collinear takes a segment with a line'
ui_expect_log 'TestDriver: done' 'the snaps, the constraints and the model checks ran'
ui_finish 'UI sketch control polygon segment snaps and constraints'
