#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/CurvatureComb.cpp app/commands/CurvatureComb.hpp
# check-all sources: app/commands/CurvatureCombCommand.cpp app/commands/CurvatureCombCommand.hpp
# check-all sources: app/sketch/SketchController.cpp app/sketch/SketchOverlay.cpp app/sketch/Sketch3dComb.cpp
# check-all sources: core/model-leaves/src/curvature_comb.rs core/model-api/src/curvature_comb.rs
# check-all sources: tools/ui-scripts/curvature-comb.mitcad-ui tools/ui-scripts/curvature-comb.json tools/cli
# check-all sources: app/commands/CurvatureCombAnalysis.cpp app/commands/CurvatureCombAnalysis.hpp
# check-all sources: app/MainWindowPrintAnalysis.cpp
# check-all sources: core/model/src/document/curvature_comb_analysis.rs
# Curvature Comb (mitcad#2520) through the real UI, the shared input script
# tools/ui-scripts/curvature-comb.mitcad-ui (also run by
# tools/ui-windows-curvature-comb-test.ps1 and
# tools/ui-macos-curvature-comb-test.sh) on the design mitcad-cli makes of
# tools/ui-scripts/curvature-comb.json. Inspect > Curvature Comb combs a
# cylinder's top edge (no inflection, radius 10 mm, its tightest bend
# marked, the whole circle under a Radius Limit of 11 mm) and OK keeps it as
# CurvatureComb1, shown, hidden, shown and edited (mitcad#3636); in Sketch2
# Inspect > Curvature Comb runs over the open sketch (mitcad#5804): an
# S-shaped spline's comb with its one inflection at (55, 0), kept as
# CurvatureComb2 and drawn by the sketch, read again while its end point
# is dragged, hidden and shown by its light bulb, and taken back by Cancel
# Sketch; the same kept and dragged in an open 3D sketch (mitcad#6229). The
# view's pictures stay in the work folder (build/ui-curvature-comb,
# overwritten by the next run; a picture is copied to the path given).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-curvature-comb-test.sh [screenshot.png]
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
shot=${1:-}
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
work=$root/build/ui-curvature-comb
mkdir -p "$work"
# Without the design locks of a run stopped while its design was open (mitcad#6030).
ui_clear_design_locks "$work"
trap 'ui_cleanup' EXIT
file=$work/curvature-comb.mitcad
"$cli" run "$here/ui-scripts/curvature-comb.json" --save "$file" > "$work/cli.log" 2>&1 ||
  { cat "$work/cli.log"; echo "FAIL: mitcad-cli: the design"; exit 1; }
export MITCAD_TEST_INPUT=$here/ui-scripts/curvature-comb.mitcad-ui
export MITCAD_TEST_WORK=$work
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$file"
for _ in $(seq 1 1500); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "curvature comb driver timed out"; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
UI_RUNNER=""
ui_expect_log 'Inspect Curvature Comb: 1 curve(s), 24 teeth each, no inflection, minimum radius 10 mm' 'an edge combed'
ui_expect_log 'Kept Curvature Comb as CurvatureComb1' 'the comb kept as an analysis'
ui_expect_log 'Sketch kept curvature comb CurvatureComb2: c' 'Inspect > Curvature Comb kept in the open sketch'
ui_expect_log 'Sketch curvature comb: c' 'a sketch curve combed in sketch mode'
ui_expect_log 'Sketch curvature comb (dragging): c' 'the comb read again while dragged'
ui_expect_log 'Sketch cancelled: Sketch2, ' 'Cancel Sketch took the kept comb back'
ui_expect_log '3D sketch kept curvature comb CurvatureComb2: c' 'Inspect > Curvature Comb kept in the open 3D sketch'
ui_expect_log '3D sketch curvature comb (dragging): c' 'the 3D sketch'\''s comb read again while dragged'
ui_expect_log 'Sketch cancelled: 3DSketch1, ' 'Cancel Sketch took the 3D sketch'\''s kept comb back'
ui_expect_log 'TestDriver: done' 'Curvature Comb through the UI'
for picture in curvature-comb-edge.png curvature-comb-sketch.png curvature-comb-dragged.png; do
  [ -s "$work/$picture" ] || ui_fail "no picture $picture"
done
echo "ok   pictures of the combs: $work/curvature-comb-edge.png, $work/curvature-comb-sketch.png"
[ -n "$shot" ] && cp "$work/curvature-comb-sketch.png" "$shot"
ui_finish 'UI curvature comb test'
