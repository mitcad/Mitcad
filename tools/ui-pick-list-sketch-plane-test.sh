#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/MainWindow.cpp app/OcctViewer.cpp app/view/PickListView.cpp app/MainWindowSketch3d.cpp
# check-all sources: app/framework/TestDriverPicks.cpp tools/cli
# check-all sources: tools/ui-scripts/pick-list-sketch-plane.mitcad-ui tools/ui-scripts/pick-list-sketch-plane.json
# A plane chosen from the view's pick list while Create Sketch waits for
# one (mitcad#3340) through the real UI: the shared input script
# tools/ui-scripts/pick-list-sketch-plane.mitcad-ui (also run by
# tools/ui-macos-pick-list-sketch-plane-test.sh) on a design that
# mitcad-cli makes (tools/ui-scripts/pick-list-sketch-plane.json): a body
# over the origin planes, Plane1 inside it. A click over XY sketches on XY,
# which the view draws over the body's top face while the pick lasts
# (mitcad#4299); a press held there lists the face and the planes behind
# it; the XY row and Plane1's start one sketch
# each on that plane, the face's row one on the face, and with the body
# Transparent the XY row one sketch and, in Create 3D Sketch, one 3D sketch
# on XY; in the Floating layout and in the Docked one.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-pick-list-sketch-plane-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-pick-list-sketch-plane.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_INPUT=$here/ui-scripts/pick-list-sketch-plane.mitcad-ui
"$cli" run "$here/ui-scripts/pick-list-sketch-plane.json" --save "$work/pick-list-sketch-plane.mitcad" || exit 1
ui_start_display
for layout in floating docked; do
  ui_layout_pass "$layout" || continue
  echo "=== $layout"
  export MITCAD_TEST_WORK=$work/$layout
  mkdir -p "$MITCAD_TEST_WORK"
  cp "$work/pick-list-sketch-plane.mitcad" "$MITCAD_TEST_WORK/pick-list-sketch-plane.mitcad"
  ui_start_app --ui=qt --no-mcp "--chrome=$layout" --open "$MITCAD_TEST_WORK/pick-list-sketch-plane.mitcad"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "pick list sketch plane driver timed out ($layout)"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'Sketch started on {"body":"F1.b0","face":"F1:top"}' "$layout: the face's row sketches on the face; a click over XY on XY (mitcad#4299)"
  ui_expect_log 'Sketch started on xy, origin ' "$layout: the XY row behind the top face starts a sketch on XY"
  ui_expect_log 'Sketch started on F2, origin ' "$layout: Plane1's row starts a sketch on Plane1"
  ui_expect_log '3D sketch started on xy, origin ' "$layout: Create 3D Sketch's XY row through the transparent face"
  grep -qE '^Create Sketch: refused pick ' "$UI_LOG" && ui_fail "$layout: a listed plane refused for the face in front"
  started=$(grep -cE '^(3D s|S)ketch started on ' "$UI_LOG")
  # One click on XY, then five rows chosen: six sketches, one each.
  [ "$started" = 6 ] || ui_fail "$layout: $started sketches started for a click and 5 rows chosen"
  echo "ok   $layout: a click and each of the 5 rows chosen started exactly one sketch"
  ui_expect_log 'TestDriver: done' "$layout: every listed support started its sketch"
done
ui_finish 'UI pick list sketch plane'
