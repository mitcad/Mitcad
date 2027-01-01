#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/simulate app/browser/BrowserPanel.cpp app/framework/NoteRow.cpp app/framework/NoteTable.cpp
# check-all sources: app/framework/CommandPanel.cpp app/framework/ListLineLayout.cpp app/resources/layout/default.json
# check-all sources: core/fea core/model/src/simulation core/model/src/document/simulation.rs core/model/src/document/simulation_mesh.rs
# check-all sources: core/model/src/document/simulation_directions.rs core/model-api/src/simulation_mesh.rs core/model-api/src/simulation_reactions.rs
# check-all sources: tools/ui-scripts/simulate-loads.mitcad-ui tools/ui-scripts/simulate-loads.json
# Load cases, forces by geometry, reactions and the mesh before the solve in
# the Simulate workspace (mitcad#6149, app/COMMANDS.md "The Simulate
# workspace: load cases, forces by geometry, reactions and the mesh before
# the solve"), the input script tools/ui-scripts/simulate-loads.mitcad-ui in
# the Floating and the Docked layout on tools/ui-scripts/simulate-loads.json:
# a force into a slanted face, a rotation, two load cases with factors, the
# mesh estimate, the mesh made and shown before the solve, each case's
# reactions beside its loads (a line hovered while a job has the model waits,
# mitcad#8087), and a contact's conductance.
# One start of the application a layout.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-simulate-loads-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-test-lib.sh"
trap ui_cleanup EXIT
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
# In the test's own cache folder, which ui_cleanup takes away.
WORK=$UI_CACHE/ui-simulate-loads
mkdir -p "$WORK"
export MITCAD_TEST_WORK=$WORK
export MITCAD_TEST_INPUT=$here/ui-scripts/simulate-loads.mitcad-ui
"$CLI" run "$here/ui-scripts/simulate-loads.json" --save "$WORK/simulate-loads.mitcad" > "$WORK/cli.log" 2>&1 ||
  { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; exit 1; }
ui_start_display

run_layout() {
  local chrome=$1 design="$WORK/simulate-loads-$1.mitcad"
  echo "--- $chrome"
  export MITCAD_TEST_LAYOUT=$chrome
  # Each layout solves: the other's results of the same study not found.
  export MITCAD_SIMULATION_CACHE=$WORK/simulation-cache-$chrome
  cp "$WORK/simulate-loads.mitcad" "$design"
  ui_start_app --ui=qt --no-mcp --chrome="$chrome" --open "$design"
  for _ in $(seq 1 500); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$chrome: the loads driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; ui_fail "$chrome: the loads driver failed"; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'TestDriver: done' \
    "$chrome: a force into a slanted face, a rotation, two load cases, the mesh before the solve, the reactions and a conductance"
}

run_layout floating
if ui_layout_part docked; then
  run_layout docked
fi
ui_finish "UI Simulate: load cases, forces by geometry and the mesh before the solve in both layouts"
