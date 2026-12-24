#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/SweepCommands.cpp app/commands/CreateCommands.cpp app/resources/layout/default.json
# check-all sources: core/model/src/features/intersection_curve.rs core/model/src/features/face_refs.rs
# check-all sources: tools/ui-scripts/projected-curve.mitcad-ui tools/ui-scripts/projected-curve.json tools/cli
# Projected Curve (mitcad#4962, GitHub mitcad/Mitcad#1669) through the real
# UI: the shared input script tools/ui-scripts/projected-curve.mitcad-ui on
# a half cylinder with a spline above it that mitcad-cli makes
# (tools/ui-scripts/projected-curve.json). The command run from the Create
# menu's Curves submenu, the spline and the side picked in the view, one way
# up refused in words, Flip down onto the side, Both Sides, OK; reopened from
# the timeline, one way flipped, OK.
#
# Runs headless on Xvfb (see ui-test-lib.sh). Its work folder,
# build/ui-projected-curve, is written over by each run.
# Usage: tools/ui-projected-curve-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
work=$root/build/ui-projected-curve
mkdir -p "$work"
# Without the design locks of a run stopped while its design was open (mitcad#6030).
ui_clear_design_locks "$work"
trap 'ui_cleanup' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=50
export MITCAD_TEST_INPUT=$here/ui-scripts/projected-curve.mitcad-ui
design=$work/projected-curve.mitcad
"$cli" run "$here/ui-scripts/projected-curve.json" --save "$design" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$design"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'projected-curve driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Command Projected Curve started' 'Projected Curve started from the Curves submenu'
ui_expect_log 'project the other way, or both ways' 'one way away from the face was refused in words'
ui_expect_log 'Added projected curve of 1 curve(s) onto 1 face(s) or bod(ies), both ways' 'the curve was added'
ui_expect_log 'Edited F5' 'the reopened curve was flipped one way'
ui_expect_log 'TestDriver: done' 'Projected Curve (mitcad#4962): every step of the script'
ui_finish 'UI projected-curve'
