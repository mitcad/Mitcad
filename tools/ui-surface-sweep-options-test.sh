#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/SurfaceCommands.cpp app/framework/CommandPanel.cpp app/framework/CommandSession.cpp
# check-all sources: core/model/src/features/sweep.rs core/ffi-kernel/src/kernel/surface_sweeps.rs
# check-all sources: geometry/src/surface_sweeps.cpp geometry/src/path_sweep.cpp tools/cli
# check-all sources: tools/ui-scripts/surface-sweep-options.mitcad-ui tools/ui-scripts/surface-sweep-options.json
# Surface Sweep's Type, Guide Rail, Taper Angle and Twist Angle (mitcad#6975,
# GitHub mitcad/Mitcad#1956) through the real UI: the input script
# tools/ui-scripts/surface-sweep-options.mitcad-ui on a design that
# mitcad-cli makes (tools/ui-scripts/surface-sweep-options.json: a path, a
# rail beside it and an open spline): the sweep with a guide rail is
# previewed and added, opens in its panel with the rail, is turned into a
# twisted Single Path and then given a taper; the saved design has the twist
# and the taper and no rail.
#
# Runs headless on Xvfb (see ui-test-lib.sh). Its files stay in
# build/ui-surface-sweep-options, written over by the next run.
# Usage: tools/ui-surface-sweep-options-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
work=$root/build/ui-surface-sweep-options
mkdir -p "$work"
ui_clear_design_locks "$work"
trap ui_cleanup EXIT
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/surface-sweep-options.mitcad-ui
design=$work/surface-sweep-options.mitcad
"$cli" run "$here/ui-scripts/surface-sweep-options.json" --save "$design" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$design"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'Surface Sweep options driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Surface Sweep Guide Rail: 1 sketch curve [sketch curve c1 of F2]' 'the guide rail is picked'
ui_expect_log 'Added surface sweep of 0 profiles and 1 curves' 'the sweep with a guide rail is added'
ui_expect_log 'Editing F4 with Surface Sweep' 'it opens in its panel'
ui_expect_log 'Edited F4' 'the edited sweep rebuilds'
ui_expect_log 'TestDriver: done' 'every step passed'
saved=$(python3 -c 'import json, sys
sweep = [f for f in json.load(open(sys.argv[1]))["features"] if f["type"] == "sweep"][0]
print("twist_angle" in sweep, "taper_angle" in sweep, "guide_rail" in sweep)' "$design")
[ "$saved" = 'True True False' ] ||
  { ui_fail "the saved sweep has a twist, a taper, a rail: '$saved', expected 'True True False'"; exit 1; }
ui_finish 'UI Surface Sweep with a guide rail, a twist and a taper'
