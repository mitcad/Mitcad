#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/simulate app/view/SimulationResultsOverlay.cpp app/browser/BrowserPanel.cpp
# check-all sources: app/browser/BrowserController.cpp app/browser/DocumentSnapshot.cpp app/framework/Ribbon.cpp
# check-all sources: core/model/src/simulation core/model/src/document/simulation.rs core/model-api/src/simulation.rs core/fea tools/cli
# check-all sources: app/view/SimulationGlyphsOverlay.cpp core/model/src/document/simulation_glyphs.rs
# check-all sources: app/MainWindowContextMenu.cpp
# The Simulate workspace's Static tab (mitcad#1335, mitcad#5712, app/COMMANDS.md "The Simulate workspace"), the
# input script tools/ui-scripts/simulate.mitcad-ui on a block with a
# material that has its elastic values (tools/ui-scripts/simulate.json):
# New Study; Fixed and Pressure on faces picked first; Check (the built-in
# steel lacks Young's modulus); Study Material (Shop steel by default);
# Check ready; Mesh Settings; Solve, the block meshed and solved
# (mitcad#2630); Results; the results' display in the view's context menu, the
# report's pictures and their files (mitcad#6974); the Browser's Simulation Studies rows (a
# load opened in its panel, a support deleted and back on Undo).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-simulate-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
ROOT=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "${TMPDIR:-$ROOT/build}/ui-simulate.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT
export MITCAD_TEST_WORK=$WORK
export MITCAD_TEST_INPUT=$here/ui-scripts/simulate.mitcad-ui
"$CLI" run "$here/ui-scripts/simulate.json" --save "$WORK/simulate.mitcad" > "$WORK/cli.log" 2>&1 ||
  { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; exit 1; }
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$WORK/simulate.mitcad"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "Simulate driver timed out"; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'TestDriver: done' "study, supports, loads, material, check, mesh, solve, results and the Browser's rows"

# The saved page: its title and the view's picture inside it.
grep -q '<h1>Static1: simulation report</h1>' "$WORK/report.html" ||
  ui_fail "the report has no title"
grep -q 'data:image/png;base64,' "$WORK/report.html" ||
  ui_fail "the report has no picture of the view"
echo "ok   the report written with its picture"

# The first view's files (mitcad#6974): its texts and color bar are drawings,
# cropped to the picture, which has the view's shape (mitcad#7830); its values are a table under it in the report. The
# second, the shape alone, has neither.
view=$WORK/stress-view-1
{ grep -Eq 'viewBox="0 0 (1200 [0-9]+|[0-9]+ 1200)"' "$view.svg" && grep -q '<text' "$view.svg" &&
  grep -q 'linearGradient' "$view.svg" && grep -q '<path' "$view.svg"; } ||
  ui_fail "the view's SVG lacks its size, its texts, its color bar or its lines"
grep -q '<text' "$WORK/stress-view-2.svg" && grep -q 'linearGradient' "$WORK/stress-view-2.svg" &&
  ui_fail "the shape alone has a color bar in its SVG"
[ "$(head -c 5 "$view.pdf")" = '%PDF-' ] || ui_fail "the view's PDF is none"
[ "$(grep -c '<th>Place</th><th>Value</th>' "$WORK/stress.html")" = 1 ] ||
  ui_fail "the report does not have one value table under its pictures"
grep -q '<td>Highest</td>' "$WORK/stress.html" || ui_fail "the value table lacks the highest value"
echo "ok   a view's PDF and SVG, and the values under its picture"
ui_finish "UI Simulate: the Simulate workspace"
