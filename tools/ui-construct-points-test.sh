#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/ConstructCommands.cpp app/commands/PlaceInputs.cpp
# check-all sources: app/sketch/Sketch3dSnaps.cpp app/sketch/Sketch3dModel.cpp app/sketch/Sketch3dDraw.cpp
# check-all sources: app/MainWindow.cpp app/MainWindowNoticeHover.cpp app/framework/NoticePlaces.cpp
# check-all sources: core/model/src/features/construction core/model/src/features/spatial_sketch.rs tools/cli
# check-all sources: tools/ui-scripts/construct-points.mitcad-ui tools/ui-scripts/construct-points.json
# Construction points for cabling and piping (mitcad#3999, the panels of
# mitcad#3953, GitHub mitcad/Mitcad#1352) through the real UI, the input
# script tools/ui-scripts/construct-points.mitcad-ui on a design that
# mitcad-cli makes (tools/ui-scripts/construct-points.json: a box, a
# cylinder, a construction plane under them, a turned Coordinate System):
# Point Offset from Plane or Face on the origin plane XY, the construction
# plane, the box's top face and the cylinder's side with Offset 0, 5 and
# -5 mm, each one undo step; Points from Coordinates cancelled, refused
# while a value is not a length, then three rows as one undo step, and two
# rows along the Coordinate System's axes; a 3D sketch line whose ends are
# picked on two of the points, linked to them, the point under the pointer
# painted. In the Floating layout (Docked in this test's twin).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-construct-points-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-construct-points.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/construct-points.mitcad-ui
"$cli" run "$here/ui-scripts/construct-points.json" --save "$work/construct-points.mitcad" || exit 1
ui_start_display

# run <layout> [app arguments...]: the input script in one layout.
run() {
  local layout=$1
  shift
  cp "$work/construct-points.mitcad" "$work/construct-points-$layout.mitcad"
  ui_start_app --ui=qt --no-mcp "$@" --open "$work/construct-points-$layout.mitcad"
  for _ in $(seq 1 2400); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "construction points driver timed out ($layout)"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'Point Offset from Plane or Face: on the curved face face F2:side0 of F2.b0' \
    "a curved face takes the point where it was clicked ($layout)"
  ui_expect_log 'Points from Coordinates: 3 features added as one undo step' \
    "three rows gave three points in one undo step ($layout)"
  ui_expect_log 'Points from Coordinates: 2 features added as one undo step' \
    "two rows along the coordinate system ($layout)"
  ui_expect_log '3D sketch snap: Linked Point: construction point Point5' \
    "the 3D sketch offers a construction point as a linked point ($layout)"
  ui_expect_log '"start_source":{"datum":"' "the line starts on a construction point ($layout)"
  ui_expect_log 'TestDriver: done' "the construction points ($layout)"
}

if ui_layout_part docked; then
  run docked
fi
# Not in the Docked twin, whose pass uses nothing this one leaves (mitcad#7777).
if ui_layout_pass floating; then
  run floating --chrome=floating
fi
ui_finish 'UI construction points'
