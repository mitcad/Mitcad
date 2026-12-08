#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# Measure's sketch rows, chains and coordinates (mitcad#3702), pictures for
# the visual check: a one-off look script, not a recurring test (its name
# is not ui-*-test.sh, so no check picks it up). The design mitcad-cli
# makes of tools/ui-scripts/measure-sketch.json, measured by
# tools/ui-scripts/measure-sketch-look.mitcad-ui in four runs that cover
# both layouts, both backgrounds and a large text size (the application
# font 175 % larger, as a system's Text size makes it):
#   floating-light       Floating, white background, text 100 %
#   floating-dark-large  Floating, dark background, text 175 %
#   docked-dark          Docked, dark background, text 100 %
#   docked-light-large   Docked, white background, text 175 %
# Each run saves <dir>/<run>-<case>.png (cases: line, points, arc, spline,
# chain, centers; the main window) and its log as <dir>/<run>.log. What to
# look at: the panel's rows whole at either size (a value too long for its
# line under its name), Start and End and the Coordinates choice; the
# component lines along the sketch's axes with their callouts, readable
# on both backgrounds; the hovered spline point and chain over the curves.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-measure-sketch-look.sh <dir>
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-test-lib.sh"
dir=${1:?usage: tools/ui-measure-sketch-look.sh <dir>}
mkdir -p "$dir"
dir=$(cd "$dir" && pwd)
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
trap 'ui_cleanup' EXIT
"$cli" run "$here/ui-scripts/measure-sketch.json" --save "$dir/sketches.mitcad" > "$dir/cli.log" 2>&1 ||
  { cat "$dir/cli.log"; ui_fail "mitcad-cli"; }
export MITCAD_TEST_WORK=$dir MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/measure-sketch-look.mitcad-ui

ui_start_display
# run layout background text-size
for run in "floating-light floating white 100" "floating-dark-large floating dark 175" \
  "docked-dark docked dark 100" "docked-light-large docked white 175"; do
  read -r name layout background size <<< "$run"
  echo "--- $name"
  export MITCAD_TEST_SHOT=$name MITCAD_TEST_BACKGROUND=$background
  if [ "$size" = 100 ]; then
    unset MITCAD_TEST_SYSTEM_TEXT_SIZE
  else
    export MITCAD_TEST_SYSTEM_TEXT_SIZE=$size
  fi
  ui_start_app --ui=qt --no-mcp "--chrome=$layout" --open "$dir/sketches.mitcad"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && ui_fail "$name: the look driver timed out"
  wait "$UI_RUNNER" || ui_fail "$name: the look driver failed: $(grep -E 'TestDriver' "$UI_LOG" | tail -6)"
  UI_RUNNER=""
  cp -f "$UI_LOG" "$dir/$name.log"
  for case in line points arc spline chain centers; do
    [ -s "$dir/$name-$case.png" ] && echo "ok   $dir/$name-$case.png"
  done
done
ui_finish "Measure sketch look pictures in $dir"
