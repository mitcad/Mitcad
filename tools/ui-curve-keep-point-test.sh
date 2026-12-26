#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/SweepCommands.cpp core/model/src/features/intersection_curve.rs
# check-all sources: tools/ui-scripts/curve-keep-point.mitcad-ui tools/ui-scripts/curve-keep-point.json
# Keep Point of an Intersection Curve in several runs (mitcad#6788, GitHub
# mitcad/Mitcad#1950) through the real UI: the shared input script
# tools/ui-scripts/curve-keep-point.mitcad-ui on a plane's section of two
# boxes that mitcad-cli makes (tools/ui-scripts/curve-keep-point.json). The
# curve opened from the timeline, both loops in the preview; a click on the
# second box keeps its loop only; opened again, the point is still there.
#
# Runs headless on Xvfb (see ui-test-lib.sh). Its work folder,
# build/ui-curve-keep-point, is written over by each run.
# Usage: tools/ui-curve-keep-point-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
work=$root/build/ui-curve-keep-point
mkdir -p "$work"
# Without the design locks of a run stopped while its design was open (mitcad#6030).
ui_clear_design_locks "$work"
trap 'ui_cleanup' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=50
export MITCAD_TEST_INPUT=$here/ui-scripts/curve-keep-point.mitcad-ui
design=$work/curve-keep-point.mitcad
"$cli" run "$here/ui-scripts/curve-keep-point.json" --save "$design" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$design"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'curve-keep-point driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'in 2 curves from ' 'both loops were previewed'
ui_expect_log 'Intersection Curve Keep Point: 1 point' 'the click became the keep point'
ui_expect_log 'Edited F4' 'the curve was edited'
ui_expect_log 'TestDriver: done' 'Keep Point (mitcad#6788): every step of the script'
ui_finish 'UI curve-keep-point'
