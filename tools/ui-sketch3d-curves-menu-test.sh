#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/MainWindowSketch3dCurves.cpp app/MainWindowSketch3d.cpp app/MainWindowVisibility.cpp
# check-all sources: app/MainWindow.cpp app/framework/Ribbon.cpp app/framework/CommandLayout.cpp
# check-all sources: app/resources/layout/default.json app/framework/TestDriver.cpp tools/cli
# check-all sources: app/sketch/Sketch3dTools.cpp app/sketch/Sketch3dController.cpp app/sketch/Sketch3dDraw.cpp
# check-all sources: app/sketch/Sketch3dFaceLimit.cpp app/sketch/Sketch3dPalette.cpp
# check-all sources: tools/ui-scripts/sketch3d-curves-menu.mitcad-ui tools/ui-scripts/sketch3d-curves-menu.json
# The 3D Curves menus of Solid > Create > Curves and Surface > Curves
# (mitcad#7918) through the real UI: the input script
# tools/ui-scripts/sketch3d-curves-menu.mitcad-ui on a design that mitcad-cli
# makes (sketch3d-curves-menu.json beside it), in the Floating layout and in
# the Docked one. Each of the six curves is started from one of the menus and
# takes its first point at once: Line without a plane (mitcad#8106), the others
# on a plane or a planar face selected before or picked after; a line runs on
# past two points on faces at different heights and is limited to a face; a
# spline leaves its plane; a face that is not planar is
# refused and the pick goes on; Esc before the pick and before the drawing
# leaves no sketch and no undo step; the finished sketch is one undo step, is
# edited again and is a Pipe's path; the saved design opens again.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sketch3d-curves-menu-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-sketch3d-curves-menu.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_LOG_PICKS=1
export MITCAD_TEST_INPUT=$here/ui-scripts/sketch3d-curves-menu.mitcad-ui
"$cli" run "$here/ui-scripts/sketch3d-curves-menu.json" --save "$work/design.mitcad" || exit 1
printf '%s\n' '[{"expect": {"feature": "Pipe1", "status": "ok"}}]' > "$work/reopened.json"
ui_start_display
for layout in floating docked; do
  ui_layout_pass "$layout" || continue
  echo "=== $layout"
  export MITCAD_TEST_WORK=$work/$layout
  mkdir -p "$MITCAD_TEST_WORK"
  file=$MITCAD_TEST_WORK/sketch3d-curves-menu.mitcad
  cp "$work/design.mitcad" "$file"
  ui_start_app --ui=qt --no-mcp "--chrome=$layout" --open "$file"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "the 3D Curves menus driver timed out ($layout)"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'TestDriver: done' "$layout: every curve of the 3D Curves menus started and drew"
  # Each entry started its own tool: Line four times (once given
  # up, once in a turned component), the others once.
  for tool in line:4 arc:1 arc_center:1 arc_tangent:1 spline:1 spline_control:1; do
    started=$(grep -cE "^3D Curves: sketch[.]${tool%:*}_3d starts sketch[.]${tool%:*}\$" "$UI_LOG")
    [ "$started" = "${tool#*:}" ] || ui_fail "$layout: ${tool%:*} started $started times, wanted ${tool#*:}"
  done
  echo "ok   $layout: each entry started its own tool"
  # The saved design: the eight sketches, none left empty, and the Pipe along
  # the line's, computed again.
  sketches=$(jq '[.features[] | select(.type == "spatial_sketch")] | length' "$file")
  empty=$(jq '[.features[] | select(.type == "spatial_sketch" and (.curves | length) == 0)] | length' "$file")
  [ "$sketches/$empty" = 8/0 ] || ui_fail "$layout: $sketches 3D sketches saved, $empty of them empty"
  "$cli" run "$work/reopened.json" --open "$file" || ui_fail "$layout: the saved design does not open again"
  echo "ok   $layout: the saved design opens again with its eight 3D sketches"
done
ui_finish 'UI 3D Curves menus'
