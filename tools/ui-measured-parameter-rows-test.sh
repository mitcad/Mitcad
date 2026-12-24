#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/InspectCommands.cpp app/commands/MeasuredParameterCommand.cpp
# check-all sources: app/commands/CommandSupport.cpp app/framework/CommandSession.cpp
# check-all sources: app/view/MeasureReadoutOverlay.cpp core/model/src/features/measured_parameter.rs
# check-all sources: tools/ui-scripts/measured-parameter-rows.mitcad-ui tools/ui-scripts/measured-parameter-rows.json
# Make Parameter… on Measure's rows of one face's boundary, a vertex's Z and
# two vertices' Δz (mitcad#6005, GitHub mitcad/Mitcad#1850) through the
# real UI: the input script tools/ui-scripts/measured-parameter-rows.mitcad-ui
# on the design mitcad-cli makes of tools/ui-scripts/measured-parameter-rows.json,
# a 40 x 20 x 10 box with a 6 mm hole through its top. The top's Total
# boundary length, Outer and Inner make boundary_length1, outer_boundary1
# and inner_boundary1; a corner's Z z1; two corners' Δz callout in the view
# dz1 (-10 mm, signed); Edit Parameters lists them with the values the model
# measures, which are checked here against the rows' (within the rows'
# rounding); Edit Feature shows dz1's Value and picks.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-measured-parameter-rows-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
# The design and the log, written again by each run.
work=$root/build/ui-measured-parameter-rows
mkdir -p "$work"
# Without the design locks of a run stopped while its design was open (mitcad#6030).
ui_clear_design_locks "$work"
trap 'ui_cleanup' EXIT
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/measured-parameter-rows.mitcad-ui
"$cli" run "$here/ui-scripts/measured-parameter-rows.json" --save "$work/box.mitcad" > "$work/cli.log" 2>&1 ||
  { cat "$work/cli.log"; ui_fail "mitcad-cli"; }
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/box.mitcad"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && ui_fail 'the Measure rows parameter driver timed out'
wait "$UI_RUNNER" ||
  ui_fail "the Measure rows parameter driver failed: $(grep -E 'TestDriver|^Panel Measure result|^Measure readout|^Context menu|^Make Parameter|^Parameters: ' "$UI_LOG" | tail -12)"
UI_RUNNER=""
ui_expect_log 'TestDriver: done' 'Make Parameter… on one face, a vertex and two vertices'
# The rows' values as Make Parameter… took them, and the parameters' values
# as Edit Parameters shows them (the model's own measure).
made() {
  grep -E "^Make Parameter: $1 = " "$UI_LOG" | tail -1 | sed -E "s/^Make Parameter: $1 = ([-0-9.e+]+) .*/\1/"
}
listed() {
  grep -E '^Parameters: ' "$UI_LOG" | tail -1 | grep -oE "\b$1 = [^;]*[(]-?[0-9.]+ " | sed -E 's/.*[(](-?[0-9.]+) $/\1/'
}
for name in boundary_length1 outer_boundary1 inner_boundary1 z1 dz1; do
  row=$(made "$name")
  model=$(listed "$name")
  [ -n "$row" ] && [ -n "$model" ] || ui_fail "$name: the row's value '$row' or the parameter's '$model' is not logged"
  # Within the parameter's shown rounding (2 or 3 decimals), sign included.
  awk -v r="$row" -v m="$model" 'BEGIN {
    d = r - m; if (d < 0) d = -d
    a = r; if (a < 0) a = -a
    exit !(d <= 0.006 + a * 1e-6)
  }' || ui_fail "$name: the parameter's value $model is not the row's $row"
  echo "$name: row $row, parameter $model"
done
ui_finish 'UI Make Parameter… on one face, a vertex and two vertices in Measure'
