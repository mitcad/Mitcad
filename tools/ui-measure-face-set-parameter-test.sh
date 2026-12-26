#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/InspectCommands.cpp app/commands/MeasuredParameterCommand.cpp
# check-all sources: app/framework/CommandSession.cpp core/model/src/features/measured_parameter.rs
# check-all sources: core/model-leaves/src/features/measured_parameter/boundary.rs core/model/src/sheet/flat.rs
# check-all sources: core/cpp/bridge/face_set.cpp core/ffi-kernel/src/kernel/face_set.rs
# check-all sources: tools/ui-scripts/measure-face-set-parameter.mitcad-ui tools/ui-scripts/measure-face-set.json
# Make Parameter… on Measure's Flat Pattern and face set rows (mitcad#5629,
# GitHub mitcad/Mitcad#1772) through the real UI: the input script
# tools/ui-scripts/measure-face-set-parameter.mitcad-ui on the design
# mitcad-cli makes of tools/ui-scripts/measure-face-set.json, a 2 mm
# bracket with two 90 degree bends and a hole. Outer in Body 1: Flat
# Pattern makes flat_outer1 with the row's value; with Tangent Chain the
# base's skin with both bends and both flanges (5 faces) makes
# boundary_length1, total_area1 and inner_boundary1 from its rows; Edit
# Parameters lists them with the values the model measures, which are
# checked here against the rows' (within the rows' rounding); Edit Feature
# shows the 5 faces.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-measure-face-set-parameter-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
# The design and the log, written again by each run.
work=$root/build/ui-measure-face-set-parameter
mkdir -p "$work"
# Without the design locks of a run stopped while its design was open (mitcad#6030).
ui_clear_design_locks "$work"
trap 'ui_cleanup' EXIT
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/measure-face-set-parameter.mitcad-ui
"$cli" run "$here/ui-scripts/measure-face-set.json" --save "$work/bracket.mitcad" > "$work/cli.log" 2>&1 ||
  { cat "$work/cli.log"; ui_fail "mitcad-cli"; }
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/bracket.mitcad"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && ui_fail 'the Measure face set parameter driver timed out'
wait "$UI_RUNNER" ||
  ui_fail "the Measure face set parameter driver failed: $(grep -E 'TestDriver|^Panel Measure result|^Make Parameter|^Parameters: ' "$UI_LOG" | tail -12)"
UI_RUNNER=""
ui_expect_log 'TestDriver: done' 'Make Parameter… on the Flat Pattern and face set rows'
# The rows' values as Make Parameter… took them, and the parameters' values
# as Edit Parameters shows them (the model's own measure).
made() {
  grep -E "^Make Parameter: $1 = " "$UI_LOG" | tail -1 | sed -E "s/^Make Parameter: $1 = ([0-9.e+-]+) .*/\1/"
}
listed() {
  grep -E '^Parameters: ' "$UI_LOG" | tail -1 | grep -oE "\b$1 = [^;]*[(][0-9.]+ " | sed -E 's/.*[(]([0-9.]+) $/\1/'
}
for name in flat_outer1 boundary_length1 total_area1 inner_boundary1; do
  row=$(made "$name")
  model=$(listed "$name")
  [ -n "$row" ] && [ -n "$model" ] || ui_fail "$name: the row's value '$row' or the parameter's '$model' is not logged"
  # Within the parameter's shown rounding (2 or 3 decimals): a boundary
  # worked out otherwise than the row's would differ by whole edges.
  awk -v r="$row" -v m="$model" 'BEGIN {
    d = r - m; if (d < 0) d = -d
    exit !(d <= 0.006 + r * 1e-6)
  }' || ui_fail "$name: the parameter's value $model is not the row's $row"
  echo "$name: row $row, parameter $model"
done
ui_finish 'UI Make Parameter… on Measure face sets and the Flat Pattern'
