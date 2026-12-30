#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/InspectCommands.cpp app/commands/MeasureHistory.cpp app/MainWindowMeasureHistory.cpp
# check-all sources: app/framework/CommandSession.cpp app/framework/CommandSessionScript.cpp app/OcctViewer.cpp
# check-all sources: app/view/PointPickCueView.cpp app/view/MeasureReadoutOverlay.cpp core/model-api/src/analysis.rs tools/cli
# check-all sources: tools/ui-scripts/measure-face-points.mitcad-ui tools/ui-scripts/measure-face-points.json
# Measure's Points on Faces (mitcad#4114) through the real UI, in the
# Floating and the Docked layout: the shared input script
# tools/ui-scripts/measure-face-points.mitcad-ui on the two joined spheres
# mitcad-cli makes of tools/ui-scripts/measure-face-points.json. Two clicks on
# the two curved faces read the Distance between the clicked points with Δx, Δy
# and Δz, checked against the known coordinates; the third click starts a new
# pair; the face under the pointer is not highlighted while the filter is on, a
# mark follows the pointer instead.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-measure-face-points-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-measure-face-points.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/measure-face-points.mitcad-ui
"$cli" run "$here/ui-scripts/measure-face-points.json" --save "$work/spheres.mitcad" || exit 1
ui_start_display

# points NAME [app arguments]: the script's steps in one layout.
points() {
  local name=$1
  shift
  echo "=== Measure Points on Faces, $name"
  ui_start_app --ui=qt --no-mcp --open "$work/spheres.mitcad" "$@"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$name: the Measure Points on Faces driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'View hover highlight: hidden' "$name: no face highlight under the pointer with Points on Faces"
  ui_expect_log 'TestDriver: done' \
    "$name: two clicked points read their Distance, Δx, Δy and Δz; the third click starts a new pair"
}

# Not in the Docked twin, whose pass uses nothing this one leaves (mitcad#7777).
if ui_layout_pass floating; then
  points "Floating" --chrome=floating
fi
if ui_layout_part docked; then
  points "Docked" --chrome=docked
fi
ui_finish 'UI Measure Points on Faces'
