#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/view/ViewToolTip.cpp app/view/ViewToolTip.hpp app/sketch/SketchController.cpp
# check-all sources: app/sketch/ShownDimensions.cpp app/view/CommentPinOverlay.cpp app/view/CenterOfMassView.cpp
# check-all sources: app/view/MeasureReadoutOverlay.cpp app/framework/TestDriverSketch.cpp
# check-all sources: tools/ui-scripts/view-tooltip-clicks.mitcad-ui tools/ui-scripts/view-tooltip-clicks.json
# One click on the geometry under each tooltip of the 3D view (mitcad#4105,
# GitHub mitcad/Mitcad#1418), through the real UI on a design that
# mitcad-cli makes (tools/ui-scripts/view-tooltip-clicks.json): a sketch
# dimension's in Edit Sketch, a shown dimension's, a comment pin's, the
# Center of Mass marker's and a Measure readout row's. In each the pointer
# rests on the item until its tip shows, then clicks once where the tip
# lies: the press goes to the view, not to the tip, and picks what is under
# it. The steps are tools/ui-scripts/view-tooltip-clicks.mitcad-ui, which
# the Windows test tools/ui-windows-view-tooltip-clicks-test.ps1 runs too.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-view-tooltip-clicks-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-view-tooltip-clicks.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/view-tooltip-clicks.mitcad-ui
"$cli" run "$here/ui-scripts/view-tooltip-clicks.json" --save "$work/tooltips.mitcad" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/tooltips.mitcad"
for _ in $(seq 1 600); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'view tooltip clicks driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
# Where each press went: the driver's own lines, which the script's wait-log
# does not see. Five presses, each to the view, none to a tooltip.
presses=$(grep -c '^TestDriver: press under the tooltip at ' "$UI_LOG")
to_view=$(grep -cE '^TestDriver: press under the tooltip at [0-9]+,[0-9]+ goes to the view ' "$UI_LOG")
grep '^TestDriver: press under the tooltip at ' "$UI_LOG" | sed 's/^/     /'
if [ "$presses" -ne 5 ] || [ "$to_view" -ne 5 ]; then
  ui_fail "five presses under a tooltip, each to the view, expected: $presses logged, $to_view to the view"
  exit 1
fi
echo 'ok   each press under a tooltip goes to the view'
ui_expect_log 'Selected: 1 sketch curve [sketch curve c' 'a sketch dimension: one click selects the line under its tooltip'
ui_expect_log 'Shown dimension hover: Sketch2 k1: ' 'a shown dimension: its tooltip shows'
ui_expect_log 'Comment pins drawn: C1 open' 'a comment pin: drawn'
ui_expect_log 'Center of Mass drawn: ' 'the Center of Mass marker: drawn'
ui_expect_log 'Measure readout callout dx at ' 'a measurement readout: its dx callout'
ui_expect_log 'TestDriver: done' 'view tooltip clicks'
ui_finish 'UI view tooltip clicks'
