#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/simulate app/browser/BrowserPanel.cpp app/framework/Ribbon.cpp app/resources/layout/default.json
# check-all sources: app/browser/BrowserController.cpp app/framework/NoteChart.cpp app/framework/NoteRow.cpp
# check-all sources: core/model/src/simulation core/model/src/document/simulation.rs core/model-api/src/simulation.rs core/fea tools/cli
# The Simulate workspace's nonlinear studies (mitcad#3279, app/COMMANDS.md "The
# Simulate workspace: nonlinear studies"), the input script
# tools/ui-scripts/simulate-nonlinear.mitcad-ui on a block with a material
# that has its elastic values and yield strength
# (tools/ui-scripts/simulate-nonlinear.json): New Study of the Type
# Nonlinear; Study Material, Fixed and Pressure; Plasticity (from the
# material, which has no curve: the Browser row's warning, mitcad#3354; then
# bilinear); Nonlinear Settings (two load steps); Check ready; Solve (meshed
# and solved in two steps); Results (the last step with the tensile
# strength, the equivalent plastic strain, Animate Steps); Convergence;
# Load–Displacement (drawn as a chart).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-simulate-nonlinear-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
ROOT=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "$ROOT/build/ui-simulate-nonlinear.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT
export MITCAD_TEST_WORK=$WORK
export MITCAD_TEST_INPUT=$here/ui-scripts/simulate-nonlinear.mitcad-ui
"$CLI" run "$here/ui-scripts/simulate-nonlinear.json" --save "$WORK/simulate-nonlinear.mitcad" > "$WORK/cli.log" 2>&1 ||
  { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; exit 1; }
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$WORK/simulate-nonlinear.mitcad"
for _ in $(seq 1 1500); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "Simulate nonlinear driver timed out"; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'TestDriver: done' "nonlinear study, plasticity, settings, check, solve, results, convergence and load-displacement"

# The steps solved and read.
grep -qE '^Simulation steps of Nonlinear1: 2 kept to 100 %, completed$' "$UI_LOG" ||
  ui_fail "the nonlinear study did not carry its load in two steps"
echo "ok   a nonlinear study solved in two load steps"
grep -qE '^Simulation load-displacement of Nonlinear1: 50 %: [0-9.e+-]+ mm; 100 %: [0-9.e+-]+ mm$' "$UI_LOG" ||
  ui_fail "the load-displacement curve was not read"
echo "ok   the load-displacement curve at a point"
# The rest of phase 5 (mitcad#3354): the curve drawn, the plastic body's
# Browser row with its law and its warning, the tensile strength.
grep -qE '^Panel Load–Displacement chart curve: Displacement [(]mm[)] / Load [(]%[)]: 3 points, ' "$UI_LOG" ||
  ui_fail "the load-displacement curve was not drawn as a chart"
echo "ok   the load-displacement curve drawn as a chart"
grep -qF 'Browser simulation: Nonlinear1 [Fixed1 fixed, Pressure1 pressure, Body1 plastic none warning] not ready' "$UI_LOG" ||
  ui_fail "a plastic body without a law had no Browser row with a warning"
grep -qF 'Browser simulation: Nonlinear1 [Fixed1 fixed, Pressure1 pressure, Body1 plastic bilinear material] ready' "$UI_LOG" ||
  ui_fail "the plastic body's Browser row did not show its bilinear law"
echo "ok   the plastic body's Browser rows"
# The note as shown: a no-break space before the unit (mitcad#6612).
NBSP=$'\xc2\xa0'
grep -qF "% of the tensile strength there (360${NBSP}MPa)" "$UI_LOG" ||
  ui_fail "the tensile strength was not shown with the results"
echo "ok   the tensile strength against the largest stress"
ui_finish "UI Simulate: nonlinear studies"
