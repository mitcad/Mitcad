#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/simulate app/view/SimulationResultsOverlay.cpp app/view/SimulationGlyphsOverlay.cpp
# check-all sources: app/framework/CommandSession.cpp app/browser/BrowserController.cpp app/browser/BrowserPanel.cpp
# check-all sources: core/fea/src/surface_lines.rs core/fea/src/structural_results.rs
# check-all sources: core/model/src/simulation core/model/src/document/simulation_glyphs.rs
# check-all sources: core/model-api/src/simulation.rs core/model-api/src/simulation_overlays.rs
# check-all sources: core/model-api/src/simulation_path.rs
# check-all sources: tools/ui-scripts/simulate-overlays.mitcad-ui tools/ui-scripts/simulate-overlays.json
# Glyphs drawn while a support's or a load's panel is open, and what is drawn
# over the results (mitcad#6728, app/COMMANDS.md "Simulate: glyphs as they
# are made, and what is drawn over the results"), the input script
# tools/ui-scripts/simulate-overlays.mitcad-ui on a block with a force on its
# top and its bottom held (tools/ui-scripts/simulate-overlays.json): the
# symbols and arrows with each pick and value, gone with Escape, the same
# after OK; the names an empty Name gets; Animate without a moment of the
# Min and Max marks; Palette, Mesh Edges, Grid and Supports and Loads,
# kept with the study and in the report's view, which is saved with a
# standing color bar of its own and printed (mitcad#7830); the kept mesh taken off by
# Hide Results; the chart of a result along an edge, which follows the result
# and the load case (mitcad#8145); Shaded glyphs; New Study's bodies from the Browser and from
# the current study. One start of the application.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-simulate-overlays-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-test-lib.sh"
trap ui_cleanup EXIT
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
# In the test's own cache folder, which ui_cleanup takes away.
WORK=$UI_CACHE/ui-simulate-overlays
mkdir -p "$WORK"
export MITCAD_TEST_WORK=$WORK
export MITCAD_TEST_PRINT_PDF=$WORK/printed.pdf
export MITCAD_TEST_PREFERENCES_DONE=Return
export MITCAD_TEST_INPUT=$here/ui-scripts/simulate-overlays.mitcad-ui
"$CLI" run "$here/ui-scripts/simulate-overlays.json" --save "$WORK/simulate-overlays.mitcad" > "$WORK/cli.log" 2>&1 ||
  { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; exit 1; }
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$WORK/simulate-overlays.mitcad"
for _ in $(seq 1 500); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "the overlays driver timed out"; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; ui_fail "the overlays driver failed"; exit 1; }
UI_RUNNER=""
ui_expect_log 'TestDriver: done' \
  "glyphs as they are made, the animation without marks, the scales, the mesh's edges, the grid and the supports and loads over the results"

# The report's view (mitcad#7830): the model without its color bar, its faces
# and texts drawings and the scene behind and the loads before it the two
# images; the bar alone; the report and the print PDFs.
model=$WORK/loads-view-1.svg
bar=$WORK/loads-view-1-color-bar.svg
{ grep -q 'Min ' "$model" && grep -q 'Max ' "$model"; } || ui_fail "the model's SVG lacks the marks' texts"
grep -q 'linearGradient' "$model" && ui_fail "the model's SVG has the color bar"
[ "$(grep -o '<image' "$model" | wc -l | tr -d ' ')" = 2 ] || ui_fail "the model's SVG does not have two images"
{ grep -q 'linearGradient' "$bar" && grep -q '<text' "$bar"; } || ui_fail "the color bar's SVG lacks its colors or its values"
grep -q '<image' "$bar" && ui_fail "the color bar's SVG has an image"
for pdf in loads.pdf printed.pdf; do
  [ "$(head -c 5 "$WORK/$pdf")" = '%PDF-' ] || ui_fail "$pdf is no PDF"
done
grep -q 'palette: Traffic Palette' "$WORK/loads.html" || ui_fail "the report's caption does not name the palette"
echo "ok   the report's view and its color bar as files of their own, the report saved and printed"
ui_finish "UI Simulate: glyphs as they are made and what is drawn over the results"
