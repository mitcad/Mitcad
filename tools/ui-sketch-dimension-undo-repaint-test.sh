#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/view/ViewPaintLayer.cpp app/view/ViewPaintLayer.hpp app/view/PictureRows.hpp
# check-all sources: app/sketch/EditTools.cpp app/sketch/SketchOverlay.cpp app/sketch/SketchController.cpp
# check-all sources: app/framework/TestDriver.cpp app/framework/TestDriverSketch.cpp
# check-all sources: tools/ui-scripts/sketch-dimension-undo-repaint.mitcad-ui
# check-all sources: tools/ui-scripts/sketch-dimension-undo-repaint.json
# Sketch Dimension on a fresh rectangle after an undo, while the view
# repaints (mitcad#4675, GitHub mitcad/Mitcad#1613: the view's repaint
# faulted while a rectangle's side was dimensioned after an undo of a
# dimension, at 125 % scaling), through the real UI on a design that
# mitcad-cli makes (tools/ui-scripts/sketch-dimension-undo-repaint.json: an
# empty Sketch1): a rectangle, Fit twice, a line made construction, Sketch
# Dimension placed and undone, another line, Sketch Dimension with 50
# typed, the value dragged, and once more 25, Undo and 30 on another side.
# The steps are tools/ui-scripts/sketch-dimension-undo-repaint.mitcad-ui,
# which tools/ui-windows-sketch-dimension-undo-repaint-test.ps1 runs on
# Windows. With MITCAD_LOG_TIMING the overlay's paints log their path: the
# preview's moves go up as changed rows (the path of the fault), and no
# paint ran out of memory.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sketch-dimension-undo-repaint-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-sketch-dimension-undo-repaint.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_LOG_TIMING=1
# The reported setup's 125 % scaling: the view's pixels are not a whole
# multiple of its logical size. The steps are the in-process driver's, in
# logical pixels.
export QT_SCALE_FACTOR=1.25
export MITCAD_TEST_INPUT=$here/ui-scripts/sketch-dimension-undo-repaint.mitcad-ui
"$cli" run "$here/ui-scripts/sketch-dimension-undo-repaint.json" --save "$work/undo-repaint.mitcad" || exit 1
# No orientation cube over the picks (the script says why).
mkdir -p "$UI_CONFIG/Mitcad"
printf '[view]\norientationCube=false\n' >> "$UI_CONFIG/Mitcad/Mitcad.conf"
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/undo-repaint.mitcad"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'dimension after undo driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Added rectangle 40 x 20 mm at (0, 0)' 'a 40 x 20 rectangle'
grep -Eq '^Construction on: \["c[0-9]+"\]$' "$UI_LOG" || { ui_fail 'the line was not made construction'; exit 1; }
echo 'ok   a line made construction'
grep -Eq '^Added dimension k[0-9]+ length d[0-9]+ = 50 mm$' "$UI_LOG" ||
  { ui_fail 'no length of 50 added after the undo'; exit 1; }
echo 'ok   the bottom side dimensioned with 50 after an undo'
grep -Eq '^Moved dimension k[0-9]+ to ' "$UI_LOG" || { ui_fail 'the dimension value was not dragged'; exit 1; }
echo 'ok   the dimension value dragged'
grep -Eq '^Added dimension k[0-9]+ length d[0-9]+ = 30 mm$' "$UI_LOG" ||
  { ui_fail 'no length of 30 added after the second undo'; exit 1; }
echo 'ok   the right side dimensioned with 30 after another undo'
ROWS=$(grep -cE '^Timing view paint layer: [0-9.]+ ms, sketch overlay, rows [0-9]+ to [0-9]+ of [0-9]+$' "$UI_LOG")
[ "$ROWS" -ge 1 ] || { ui_fail 'no overlay paint went up as changed rows'; exit 1; }
echo "ok   $ROWS overlay paint(s) went up as changed rows"
if grep -Eq "^View paint layer '[^']+': no memory for a picture" "$UI_LOG"; then
  ui_fail 'a paint layer ran out of memory'
  exit 1
fi
echo 'ok   no paint layer ran out of memory'
ui_expect_log 'TestDriver: done' 'Sketch Dimension after an undo, while the view repaints'
ui_finish 'UI sketch dimension after undo while the view repaints'
