#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/simulate/MainWindowSimulateMesh.cpp app/simulate/MeshingText.cpp app/simulate/MainWindowSimulate.cpp
# check-all sources: core/tetmesh/src core/model/src/simulation/meshing.rs core/model/src/document/simulation.rs
# check-all sources: core/model/src/document/simulation_mesh.rs core/model-api/src/simulation_mesh.rs
# check-all sources: tools/ui-scripts/simulate-meshing.mitcad-ui tools/ui-scripts/simulate-meshing.json
# The status line while a study of one body is meshed (mitcad#6747,
# app/COMMANDS.md "The Simulate workspace: how far a meshing is"), the input
# script tools/ui-scripts/simulate-meshing.mitcad-ui on
# tools/ui-scripts/simulate-meshing.json: Solve and Generate Mesh name the
# body and what is done to it, step by step and without a percent, and
# Cancel Solve stops the meshing. One start: the words are the same in every
# layout.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-simulate-meshing-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-test-lib.sh"
trap ui_cleanup EXIT
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
# In the test's own cache folder, which ui_cleanup takes away.
WORK=$UI_CACHE/ui-simulate-meshing
mkdir -p "$WORK"
export MITCAD_TEST_WORK=$WORK MITCAD_SIMULATION_CACHE=$WORK/simulation-cache
export MITCAD_TEST_INPUT=$here/ui-scripts/simulate-meshing.mitcad-ui
"$CLI" run "$here/ui-scripts/simulate-meshing.json" --save "$WORK/block.mitcad" > "$WORK/cli.log" 2>&1 ||
  { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; exit 1; }
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$WORK/block.mitcad"
for _ in $(seq 1 450); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'the meshing driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; ui_fail 'the meshing driver failed'; exit 1; }
UI_RUNNER=""
ui_expect_log 'TestDriver: done' 'Solve and Generate Mesh say what is done to the one body, and Cancel Solve stops it'
ui_finish 'UI Simulate: how far a meshing is'
