#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/view/ViewToolTip.cpp app/view/ViewToolTip.hpp app/sketch/SketchController.cpp
# check-all sources: app/sketch/SketchOverlay.cpp app/framework/TestDriverSketch.cpp
# check-all sources: tools/ui-scripts/view-tooltip-click.mitcad-ui tools/ui-scripts/view-tooltip-click.json
# A click on geometry under a 3D view tooltip (mitcad#4105, GitHub
# mitcad/Mitcad#1418), through the real UI on a design that mitcad-cli makes
# (tools/ui-scripts/view-tooltip-click.json): in Edit Sketch the pointer
# rests on a dimension's value until its tooltip shows, then moves onto a
# sketch line the tooltip covers and clicks once at once: the press goes to
# the view (the tooltip's window lets the pointer through), not to the
# tooltip, and the line is selected. The steps are
# tools/ui-scripts/view-tooltip-click.mitcad-ui.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-view-tooltip-click-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-view-tooltip-click.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/view-tooltip-click.mitcad-ui
"$cli" run "$here/ui-scripts/view-tooltip-click.json" --save "$work/tooltip.mitcad" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/tooltip.mitcad"
for _ in $(seq 1 300); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'view tooltip click driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
# Fixed strings: the press line is "TestDriver: press under the tooltip at
# x,y goes to the view".
ui_expect_log ' goes to the view' 'the press under the tooltip reaches the view'
ui_expect_log 'Selected: 1 sketch curve [sketch curve c4 of F1' 'one click selects the line under the tooltip'
ui_expect_log 'TestDriver: done' 'view tooltip click'
ui_finish 'UI view tooltip click'
