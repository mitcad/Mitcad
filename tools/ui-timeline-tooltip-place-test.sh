#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/browser/TimelineWidget.cpp app/browser/TimelineWidget.hpp
# check-all sources: app/browser/TimelineTipPlace.hpp app/framework/TestDriverPointer.cpp
# check-all sources: tools/ui-scripts/timeline-tooltip-place.mitcad-ui
# check-all sources: tools/ui-scripts/timeline-tooltip-place-window.mitcad-ui
# check-all sources: tools/ui-scripts/timeline-filter-default.json tools/cli
# A Timeline strip cell's and the marker's tooltip never over the cell or
# the marker (mitcad#6004): Qt put a tooltip below and right of the cell's
# middle, over the lower half of its icon, where a click hit the tooltip
# instead of selecting the feature. Through the real UI, the input scripts
# tools/ui-scripts/timeline-tooltip-place.mitcad-ui and
# timeline-tooltip-place-window.mitcad-ui, on a design of three components
# that mitcad-cli makes (tools/ui-scripts/timeline-filter-default.json); the
# driver's timeline-tooltip-clear step reads the shown tooltip's geometry
# against the cell's (and what a click on each point of the cell hits):
#   1. Floating: a feature's and a sketch's cell, a click on the cell while
#      its tooltip shows, the marker with features of components not shown;
#      then the Timeline in a window of its own (mitcad#3663).
#   2. Docked, the strip near the screen's bottom edge: the same.
#   3. Docked at the largest Icon size (appearance/iconSize 200): the same.
# The placement rule at the screen's edges (top, bottom, left, right) is the
# unit test timeline_tip_place (app.unit).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-timeline-tooltip-place-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-test-lib.sh"
trap 'ui_cleanup' EXIT
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
# The design and the settings go in the test's own settings folder, which
# ui_cleanup removes.
work=$UI_CONFIG/timeline-tooltip-place
mkdir -p "$work" "$UI_CONFIG/Mitcad"
export MITCAD_TEST_WORK=$work
CONF=$UI_CONFIG/Mitcad/Mitcad.conf
"$cli" run "$here/ui-scripts/timeline-filter-default.json" --save "$work/tooltip-place.mitcad" || exit 1
ui_start_display

# The Floating run's steps: in the design window, then in a window of its own.
cat "$here/ui-scripts/timeline-tooltip-place.mitcad-ui" \
  "$here/ui-scripts/timeline-tooltip-place-window.mitcad-ui" > "$work/floating.mitcad-ui"

# run_script <script file> <layout> <what>: the app in that layout with the
# input script on the design, until the script ends.
run_script() {
  echo "--- $3"
  export MITCAD_TEST_INPUT=$1
  ui_start_app --ui=qt --no-mcp "--chrome=$2" --open "$work/tooltip-place.mitcad"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$3: the driver timed out"; exit 1; }
  wait "$UI_RUNNER" || {
    grep -E 'TestDriver|^Timeline tooltip' "$UI_LOG" | tail -12 >&2
    ui_fail "$3: the driver failed"
    exit 1
  }
  UI_RUNNER=""
  ui_expect_log 'TestDriver: done' "$3: the script ran to its end"
  grep -E '^Timeline tooltip clear of ' "$UI_LOG" | sed 's/^/     /'
}

run_script "$work/floating.mitcad-ui" floating 'Floating, then the Timeline in a window of its own'
ui_expect_log 'Timeline tooltip clear of Extrude1: above, 4 px' 'Floating: a feature'"'"'s tooltip right above its cell'
ui_expect_log 'Timeline tooltip clear of marker: above, 4 px' 'Floating: the marker'"'"'s tooltip right above it'
ui_expect_log 'Timeline in its own window: ' 'the Timeline in a window of its own, its tooltips clear too'

run_script "$here/ui-scripts/timeline-tooltip-place.mitcad-ui" docked 'Docked, the strip near the screen'"'"'s bottom edge'
ui_expect_log 'Timeline tooltip clear of Sketch1: above, 4 px' 'Docked: a sketch'"'"'s tooltip right above its cell'

printf '\n[appearance]\niconSize=200\n' >> "$CONF"
run_script "$here/ui-scripts/timeline-tooltip-place.mitcad-ui" docked 'Docked at the largest Icon size'
ui_expect_log 'Text and icon size: Text size 100%, Icon size 200%' 'the largest Icon size is taken'
ui_expect_log 'Timeline tooltip clear of Extrude1: above, 4 px' 'the largest Icon size: the tooltip right above the cell'
ui_finish 'UI Timeline tooltip place'
