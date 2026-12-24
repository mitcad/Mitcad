#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/simulate app/view/SimulationResultsOverlay.cpp app/browser/BrowserPanel.cpp
# check-all sources: app/browser/BrowserController.cpp app/browser/DocumentSnapshot.cpp app/framework/Ribbon.cpp
# check-all sources: core/model/src/simulation core/model/src/document/simulation.rs core/model-api/src/simulation.rs core/fea tools/cli
# check-all sources: app/view/SimulationGlyphsOverlay.cpp core/model/src/document/simulation_glyphs.rs
# The Simulate workspace's Static tab (mitcad#1335, mitcad#5712, app/COMMANDS.md "The Simulate workspace"), the
# input script tools/ui-scripts/simulate.mitcad-ui on a block with a
# material that has its elastic values (tools/ui-scripts/simulate.json):
# New Study; Fixed and Pressure on faces picked first; Check (the built-in
# steel lacks Young's modulus); Study Material (Shop steel by default);
# Check ready; Mesh Settings; Solve, the block meshed and solved
# (mitcad#2630); Results; the Browser's Simulation Studies rows (a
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
WORK=$(mktemp -d "$ROOT/build/ui-simulate.XXXXXX")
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

# Simulate is a workspace of its own (mitcad#5712): the Design workspace
# has no Simulate tab, the Simulate workspace a tab per study type.
grep -qE '^Ribbon workspace: DESIGN [(]tabs SOLID, SURFACE, MESH, SHEET PARTS, ASSEMBLY, BUILD, MANAGE[)]$' "$UI_LOG" ||
  ui_fail "the Design workspace's tabs are not Solid to Build and Manage"
grep -qE '^Ribbon workspace: SIMULATE [(]tabs SIMULATE_STATIC, SIMULATE_MODAL, SIMULATE_BUCKLING, SIMULATE_THERMAL, SIMULATE_THERMAL_STRESS, SIMULATE_NONLINEAR, SIMULATE_FATIGUE, SIMULATE_TOPOLOGY, SIMULATE_PRINT_STRENGTH, SIMULATE_AERODYNAMICS, SIMULATE_PROPELLER, SIMULATE_PUMP, SIMULATE_AIRFLOW[)]$' "$UI_LOG" ||
  ui_fail "the Simulate workspace's tabs are not the study types"
echo "ok   the Simulate workspace's tabs are the study types"

# Solve meshes the block (mitcad#2630) and solves it.
grep -qE '^Simulation solved Static1: 1 load case[(]s[)], solved$' "$UI_LOG" ||
  ui_fail "Solve did not mesh and solve the study"
echo "ok   Solve meshes and solves"
ui_finish "UI Simulate: the Simulate workspace"
