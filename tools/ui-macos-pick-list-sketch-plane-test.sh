#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/MainWindow.cpp app/OcctViewer.cpp app/view/PickListView.cpp app/MainWindowSketch3d.cpp
# check-all sources: app/framework/TestDriverPicks.cpp tools/cli
# check-all sources: tools/ui-scripts/pick-list-sketch-plane.mitcad-ui tools/ui-scripts/pick-list-sketch-plane.json
# A plane chosen from the view's pick list while Create Sketch waits for
# one (mitcad#3340) in the Qt frontend on macOS, as
# tools/ui-pick-list-sketch-plane-test.sh on Linux: the shared steps
# tools/ui-scripts/pick-list-sketch-plane.mitcad-ui on a design that
# mitcad-cli makes (tools/ui-scripts/pick-list-sketch-plane.json: a body
# over the origin planes, Plane1 inside it), in the Floating and the Docked
# layout. A click over XY sketches on XY, which the view draws over the
# body's top face while the pick lasts (mitcad#4299); a press held there
# lists the face and the planes behind it; the XY
# row and Plane1's start one sketch each on that plane, the face's row one
# on the face, and with the body Transparent the XY row one sketch and, in
# Create 3D Sketch, one 3D sketch on XY.
# Usage: tools/ui-macos-pick-list-sketch-plane-test.sh <app> <mitcad-cli> <output>
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=tools/ui-macos-lib.sh
. "$here/ui-macos-lib.sh"
if [ "$#" != 3 ]; then
  echo 'usage: ui-macos-pick-list-sketch-plane-test.sh <app> <cli> <output>' >&2
  exit 2
fi
ui_init "$1" "$3"
cli=$2
UI_TIMEOUT=240
export MITCAD_TEST_WORK=$UI_OUT/files
rm -rf "$MITCAD_TEST_WORK"
mkdir -p "$MITCAD_TEST_WORK"
"$cli" run "$here/ui-scripts/pick-list-sketch-plane.json" --save "$MITCAD_TEST_WORK/pick-list-sketch-plane.mitcad" \
  > "$UI_OUT/setup.log" 2>&1 ||
  { cat "$UI_OUT/setup.log"; echo 'FAIL: mitcad-cli run pick-list-sketch-plane.json' >&2; exit 1; }
for layout in floating docked; do
  design=$MITCAD_TEST_WORK/pick-list-sketch-plane-$layout.mitcad
  cp "$MITCAD_TEST_WORK/pick-list-sketch-plane.mitcad" "$design"
  MITCAD_TEST_INPUT=$here/ui-scripts/pick-list-sketch-plane.mitcad-ui MITCAD_TEST_STEP_MS=100 \
    ui_run_app "pick-list-sketch-plane-$layout" --ui=qt --no-recovery --no-mcp --no-native-dialogs \
    "--chrome=$layout" --open "$design"
  ui_expect_log '^Sketch started on [{]"body":"F1[.]b0","face":"F1:top"[}]' "the face's row sketches on the face; a click over XY on XY, mitcad#4299 ($layout)"
  ui_expect_log '^Pick list chose plane xy ' "the XY row chosen from the list ($layout)"
  ui_expect_log '^Sketch started on xy, origin ' "a sketch started on XY behind the top face ($layout)"
  ui_expect_log '^Sketch started on F2, origin ' "a sketch started on Plane1 behind the top face ($layout)"
  ui_expect_log '^3D sketch started on xy, origin ' "a 3D sketch started on XY through the transparent face ($layout)"
  if grep -qE '^Create Sketch: refused pick ' "$UI_LOG_FILE"; then
    ui_fail "a listed plane refused for the face in front ($layout)"
  else
    ui_pass "no listed plane refused for the face in front ($layout)"
  fi
  # One click on XY, then five rows chosen: six sketches, one each.
  chosen=$(grep -cE '^Pick list chose ' "$UI_LOG_FILE")
  started=$(grep -cE '^(3D s|S)ketch started on ' "$UI_LOG_FILE")
  if [ "$chosen" = 5 ] && [ "$started" = 6 ]; then
    ui_pass "a click and each of the 5 rows chosen started exactly one sketch ($layout)"
  else
    ui_fail "$chosen rows chosen, $started sketches started; wanted 5 and 6 ($layout)"
  fi
  ui_expect_log '^TestDriver: done' "every listed support started its sketch ($layout)"
  ui_expect_no_log 'TestDriver: FAIL' "no failed pick list sketch assertion ($layout)"
done
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt pick list sketch plane'
