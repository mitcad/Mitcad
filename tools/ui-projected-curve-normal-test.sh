#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/SweepCommands.cpp app/commands/CreateCommands.cpp app/resources/layout/default.json
# check-all sources: core/model/src/features/intersection_curve.rs geometry/src/nearest_curve.cpp
# check-all sources: tools/ui-scripts/projected-curve-normal.mitcad-ui tools/ui-scripts/projected-curve-normal.json tools/cli
# Projected Curve normal to the faces (mitcad#6977, GitHub
# mitcad/Mitcad#1958) through the real UI: the shared input script
# tools/ui-scripts/projected-curve-normal.mitcad-ui on a half cylinder with
# a Blend Curve above it that mitcad-cli makes
# (tools/ui-scripts/projected-curve-normal.json). The Blend Curve and the
# side picked in the view, the direction asked for, Normal to Faces without
# the direction's rows, OK; reopened from the timeline with its projection.
#
# Runs headless on Xvfb (see ui-test-lib.sh). Its work folder,
# build/ui-projected-curve-normal, is written over by each run.
# Usage: tools/ui-projected-curve-normal-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
work=$root/build/ui-projected-curve-normal
mkdir -p "$work"
# Without the design locks of a run stopped while its design was open (mitcad#6030).
ui_clear_design_locks "$work"
trap 'ui_cleanup' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=50
export MITCAD_TEST_INPUT=$here/ui-scripts/projected-curve-normal.mitcad-ui
design=$work/projected-curve-normal.mitcad
"$cli" run "$here/ui-scripts/projected-curve-normal.json" --save "$design" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$design"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'projected-curve-normal driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Select the direction to project the curve along' 'a curve feature along a direction asked for one'
ui_expect_log 'or bod(ies), normal to the faces' 'the curve was added normal to the faces'
ui_expect_log 'Edited F5' 'the reopened curve was kept normal to the faces'
ui_expect_log 'TestDriver: done' 'Projected Curve normal to the faces (mitcad#6977): every step of the script'
ui_finish 'UI projected-curve-normal'
